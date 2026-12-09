"""Reader for the Ristar 68000 sound module: songs, sound effects and PCM tables.

Everything here is static: the ROM image is read, never executed.  The addresses
and field layouts are documented in docs/notes/sound_driver_68k.md.
"""

from dataclasses import dataclass, field


class Layout:
    def __init__(self, song_table=0x0C852A, song_count=34,
                 effect_table=0x0CA2F6, effect_count=0x79,
                 priority_table=0x0C85B2, priority_count=0xCC,
                 pcm_note_table=0x0C83E2, pcm_note_count=46,
                 pcm_command_table=0x0C849A, pcm_command_count=36,
                 sample_table=0x0CC100, sample_count=59,
                 fm_fnum_table=0x0C9A84, fm_fnum_count=12,
                 psg_divider_table=0x0C9C44, psg_divider_count=69,
                 instrument_size=25, channel_size=0x34,
                 state_base=0x0FFE000, channel_base=0x4A,
                 song_fm_specs=0x0C916A, song_psg_specs=0x0C9172):
        self.song_table = song_table
        self.song_count = song_count
        self.effect_table = effect_table
        self.effect_count = effect_count
        self.priority_table = priority_table
        self.priority_count = priority_count
        self.pcm_note_table = pcm_note_table
        self.pcm_note_count = pcm_note_count
        self.pcm_command_table = pcm_command_table
        self.pcm_command_count = pcm_command_count
        self.sample_table = sample_table
        self.sample_count = sample_count
        self.fm_fnum_table = fm_fnum_table
        self.fm_fnum_count = fm_fnum_count
        self.psg_divider_table = psg_divider_table
        self.psg_divider_count = psg_divider_count
        self.instrument_size = instrument_size
        self.channel_size = channel_size
        self.state_base = state_base
        self.channel_base = channel_base
        self.song_fm_specs = song_fm_specs
        self.song_psg_specs = song_psg_specs


DEFAULT_LAYOUT = Layout()

PCM = "pcm"
FM = "fm"
PSG = "psg"

CHANNELS_PER_SONG = 10
SONG_FM_CHANNELS = 7
SONG_PSG_CHANNELS = 3
SONG_PCM_CHANNELS = 2

COMMAND_PARAMETERS = {
    0xE0: 1, 0xE1: 1, 0xE2: 1, 0xE3: 0,
    0xE5: 2, 0xE6: 1, 0xE7: 0, 0xE8: 1, 0xE9: 2,
    0xEA: 2, 0xEB: 1, 0xEC: 1, 0xED: 2, 0xEE: 2,
    0xEF: 1, 0xF0: 4, 0xF1: 2, 0xF2: 0,
    0xF3: 1, 0xF4: 1, 0xF5: 1, 0xF8: 2,
    0xF9: 0, 0xFA: 1, 0xFB: 1, 0xFC: 0, 0xFD: 0,
    0xFE: 4,
}

SUBCOMMAND_PARAMETERS = {
    0x00: 4, 0x01: 1, 0x02: 1, 0x03: 2,
    0x04: 0, 0x05: 1, 0x06: 1, 0x07: 2,
    0x08: 1, 0x09: 1,
}

# 0xFF07 jumps when this flag is non-zero; the game writes it in work RAM and
# the tool defaults to the non-zero path (the common case for this cartridge).
DEFAULT_REGION_FLAG = 1


class Rom:
    def __init__(self, data, layout=None):
        self.data = bytes(data)
        self.layout = layout or DEFAULT_LAYOUT

    @classmethod
    def from_file(cls, path, layout=None):
        with open(path, "rb") as handle:
            return cls(handle.read(), layout)

    def __len__(self):
        return len(self.data)

    def u8(self, address):
        if address < 0 or address >= len(self.data):
            raise SequenceError(address, "read outside the ROM")
        return self.data[address]

    def u16(self, address):
        return (self.u8(address) << 8) | self.u8(address + 1)

    def u32(self, address):
        return (self.u16(address) << 16) | self.u16(address + 2)

    def s16(self, address):
        value = self.u16(address)
        return value - 0x10000 if value & 0x8000 else value

    def s8(self, address):
        value = self.u8(address)
        return value - 0x100 if value & 0x80 else value


class SequenceError(Exception):
    def __init__(self, address, message):
        super().__init__("%s at 0x%06X" % (message, address))
        self.address = address
        self.message = message


@dataclass
class Unknown:
    address: int
    byte: int
    reason: str
    channel: str = ""

    def text(self):
        where = " (%s)" % self.channel if self.channel else ""
        return "0x%06X: %s%s" % (self.address, self.reason, where)


@dataclass
class Sequence:
    start: int
    ticks: int = 0
    commands: int = 0
    instruments: dict = field(default_factory=dict)
    samples: dict = field(default_factory=dict)
    notes: int = 0
    rests: int = 0
    end: str = ""
    loop_to: int = -1
    unknown: list = field(default_factory=list)
    histogram: dict = field(default_factory=dict)


class SequenceWalker:
    """Walks one channel stream the way the 68000 channel handler does.

    A "tick" is one unit of the channel's duration counter: a note with
    duration D occupies D ticks before the tempo accumulator shortens it.
    """

    def __init__(self, rom, start, kind, multiplier=1,
                 region=DEFAULT_REGION_FLAG, max_commands=200000,
                 max_ticks=2000000):
        self.rom = rom
        self.start = start
        self.kind = kind
        self.multiplier = multiplier & 0xFF
        self.region = region
        self.max_commands = max_commands
        self.max_ticks = max_ticks

    def _duration(self, byte):
        value = byte
        for _ in range(self.multiplier - 1):
            value = (value + byte) & 0xFF
        return value if value else 256

    def walk(self, name=""):
        result = Sequence(self.start)
        pc = self.start
        stack = []
        counters = [0, 0, 0, 0]
        seen = set()
        last_duration = 0
        histogram = result.histogram

        def state():
            return (pc, tuple(counters), tuple(stack))

        while True:
            try:
                marker = state()
                if marker in seen:
                    result.end = "loop"
                    result.loop_to = pc
                    return result
                seen.add(marker)
                if result.commands >= self.max_commands:
                    result.end = "command limit"
                    return result
                if result.ticks > self.max_ticks:
                    result.end = "tick limit"
                    return result
                byte = self.rom.u8(pc)
            except SequenceError as error:
                result.unknown.append(Unknown(error.address, -1,
                                              error.message, name))
                result.end = "invalid"
                return result

            if byte < 0x80:
                pc += 1
                result.commands += 1
                histogram["duration"] = histogram.get("duration", 0) + 1
                result.ticks += self._duration(byte)
                last_duration = self._duration(byte)
                continue

            if byte < 0xE0:
                pc += 1
                result.commands += 1
                if byte == 0x80:
                    result.rests += 1
                    histogram["rest"] = histogram.get("rest", 0) + 1
                elif self.kind == PCM:
                    result.samples[byte & 0x7F] = (
                        result.samples.get(byte & 0x7F, 0) + 1
                    )
                else:
                    result.notes += 1
                    histogram["note"] = histogram.get("note", 0) + 1
                if self.rom.u8(pc) < 0x80:
                    last_duration = self._duration(self.rom.u8(pc))
                    pc += 1
                    result.ticks += last_duration
                else:
                    result.ticks += last_duration or 256
                continue

            command = byte
            pc += 1
            result.commands += 1
            key = "cmd%02X" % command
            histogram[key] = histogram.get(key, 0) + 1

            if command == 0xF2:
                result.end = "stop"
                return result

            if command == 0xE4:
                if pc >= len(self.rom):
                    result.unknown.append(Unknown(pc, -1,
                                                  "truncated 0xE4 command",
                                                  name))
                    result.end = "invalid"
                    return result
                envelope_type = self.rom.u8(pc)
                pc += 1
                key = "pan_type%d" % envelope_type
                histogram[key] = histogram.get(key, 0) + 1
                if envelope_type:
                    pc += 4
                continue

            if command == 0xEF:
                instrument = self.rom.u8(pc)
                result.instruments[instrument] = (
                    result.instruments.get(instrument, 0) + 1
                )
                pc += 1
                continue

            if command == 0xFA:
                self.multiplier = self.rom.u8(pc)
                pc += 1
                continue

            if command == 0xFB:
                pc += 1
                continue

            if command == 0xFF:
                sub = self.rom.u8(pc)
                pc += 1
                if sub not in SUBCOMMAND_PARAMETERS:
                    result.unknown.append(Unknown(
                        pc - 1, sub, "unknown 0xFF subcommand 0x%02X" % sub,
                        name))
                    result.end = "unknown command"
                    return result
                key = "sub%02X" % sub
                histogram[key] = histogram.get(key, 0) + 1
                if sub == 0x02:
                    self.multiplier = self.rom.u8(pc)
                elif sub == 0x07:
                    if self.region:
                        pc = (pc + 2 + self.rom.s16(pc)) & 0xFFFFFF
                    else:
                        pc += 2
                    continue
                pc += SUBCOMMAND_PARAMETERS[sub]
                continue

            if command == 0xF6:
                delta = self.rom.s16(pc)
                pc = (pc + 2 + delta) & 0xFFFFFF
                continue

            if command == 0xF7:
                slot = self.rom.u8(pc)
                count = self.rom.u8(pc + 1)
                delta = self.rom.s16(pc + 2)
                pc += 4
                if slot >= len(counters):
                    result.unknown.append(Unknown(
                        pc - 4, command, "0xF7 slot %d out of range" % slot,
                        name))
                    result.end = "unknown command"
                    return result
                if counters[slot] == 0:
                    counters[slot] = count
                counters[slot] = (counters[slot] - 1) & 0xFF
                if counters[slot]:
                    pc = (pc + delta) & 0xFFFFFF
                continue

            if command == 0xF8:
                delta = self.rom.s16(pc)
                stack.append(pc + 2)
                pc = (pc + 2 + delta) & 0xFFFFFF
                continue

            if command == 0xF9:
                if not stack:
                    result.end = "return without call"
                    return result
                pc = stack.pop()
                continue

            parameters = COMMAND_PARAMETERS.get(command)
            if parameters is None:
                result.unknown.append(Unknown(
                    pc - 1, command, "unknown command 0x%02X" % command, name))
                result.end = "unknown command"
                return result
            pc += parameters


@dataclass
class SongChannel:
    index: int
    address: int
    kind: str
    spec: int
    transpose: int
    volume: int
    sequence: Sequence


@dataclass
class Song:
    index: int
    address: int
    instrument_table: int
    fm_channels: int
    psg_channels: int
    multiplier: int
    tempo: int
    channels: list

    @property
    def ticks(self):
        return max((c.sequence.ticks for c in self.channels), default=0)

    @property
    def instruments(self):
        used = {}
        for channel in self.channels:
            for instrument, count in channel.sequence.instruments.items():
                used[instrument] = used.get(instrument, 0) + count
        return used


@dataclass
class EffectChannel:
    index: int
    flags: int
    spec: int
    address: int
    kind: str
    transpose: int
    volume: int
    sequence: Sequence


@dataclass
class Effect:
    index: int
    command: int
    address: int
    instrument_table: int
    multiplier: int
    channels: list

    @property
    def ticks(self):
        return max((c.sequence.ticks for c in self.channels), default=0)

    @property
    def instruments(self):
        used = {}
        for channel in self.channels:
            for instrument, count in channel.sequence.instruments.items():
                used[instrument] = used.get(instrument, 0) + count
        return used


@dataclass
class PcmNote:
    index: int
    byte: int
    priority: int
    mode: str
    descriptor: int


@dataclass
class PcmCommand:
    index: int
    command: int
    byte: int
    priority: int
    mode: str
    descriptor: int


@dataclass
class Sample:
    index: int
    address: int
    length: int
    bank: int
    pointer: int
    first_block: int
    remaining: int


class SoundData:
    def __init__(self, rom):
        self.rom = rom
        self.layout = rom.layout

    # -- songs ---------------------------------------------------------

    def song_address(self, index):
        return self.rom.u32(self.layout.song_table + 4 * (index - 1))

    def channel_specs(self, address):
        return [self.rom.u8(address + i) for i in range(CHANNELS_PER_SONG)]

    @staticmethod
    def _kind_for_song_channel(index):
        if index < SONG_PCM_CHANNELS:
            return PCM
        if index < SONG_PCM_CHANNELS + (SONG_FM_CHANNELS - SONG_PCM_CHANNELS):
            return FM
        return PSG

    def song(self, index, region=DEFAULT_REGION_FLAG):
        header = self.song_address(index)
        instrument_table = header + self.rom.u16(header)
        fm_channels = self.rom.u8(header + 2)
        psg_channels = self.rom.u8(header + 3)
        multiplier = self.rom.u8(header + 4)
        tempo = self.rom.u8(header + 5)
        specs = self.channel_specs(self.layout.song_fm_specs)
        fm_specs = specs[:CHANNELS_PER_SONG]
        psg_specs = self.channel_specs(self.layout.song_psg_specs)[
            :SONG_PSG_CHANNELS]
        read = header + 6
        channels = []
        for position in range(fm_channels):
            address = header + self.rom.u16(read)
            transpose = self.rom.s8(read + 2)
            volume = self.rom.u8(read + 3)
            read += 4
            spec = fm_specs[position] if position < len(fm_specs) else 0
            kind = self._kind_for_song_channel(position)
            walker = SequenceWalker(self.rom, address, kind, multiplier,
                                    region)
            channels.append(SongChannel(position, address, kind, spec,
                                        transpose, volume, walker.walk(
                                            "song %d channel %d"
                                            % (index, position))))
        for position in range(psg_channels):
            address = header + self.rom.u16(read)
            transpose = self.rom.s8(read + 2)
            volume = self.rom.u8(read + 3)
            read += 6
            index_in_song = fm_channels + position
            spec = psg_specs[position] if position < len(psg_specs) else 0
            walker = SequenceWalker(self.rom, address, PSG, multiplier, region)
            channels.append(SongChannel(index_in_song, address, PSG, spec,
                                        transpose, volume, walker.walk(
                                            "song %d channel %d"
                                            % (index, index_in_song))))
        return Song(index, header, instrument_table, fm_channels, psg_channels,
                    multiplier, tempo, channels)

    def songs(self, region=DEFAULT_REGION_FLAG):
        return [self.song(i + 1, region)
                for i in range(self.layout.song_count)]

    # -- effects -------------------------------------------------------

    def effect_address(self, index):
        return self.rom.u32(self.layout.effect_table + 4 * (index - 1))

    @staticmethod
    def _kind_for_spec(spec):
        if spec in (0x10, 0x11):
            return PCM
        if spec >= 0x80:
            return PSG
        return FM

    def effect(self, index, region=DEFAULT_REGION_FLAG):
        record = self.effect_address(index)
        instrument_table = record + self.rom.u16(record)
        multiplier = self.rom.u8(record + 2)
        count = self.rom.u8(record + 3)
        channels = []
        read = record + 4
        for position in range(count):
            flags = self.rom.u8(read)
            spec = self.rom.u8(read + 1)
            address = record + self.rom.u16(read + 2)
            transpose = self.rom.s8(read + 4)
            volume = self.rom.u8(read + 5)
            read += 6
            kind = self._kind_for_spec(spec)
            walker = SequenceWalker(self.rom, address, kind, multiplier,
                                    region)
            channels.append(EffectChannel(position, flags, spec, address, kind,
                                          transpose, volume, walker.walk(
                                              "effect 0x%02X channel %d"
                                              % (index, position))))
        if index - 1 < 0x70:
            command = 0x20 + index - 1
        else:
            command = 0xE0 + (index - 1 - 0x70)
        return Effect(index, command, record, instrument_table,
                      multiplier, channels)

    def effects(self, region=DEFAULT_REGION_FLAG):
        return [self.effect(i + 1, region)
                for i in range(self.layout.effect_count)]

    # -- PCM tables ----------------------------------------------------

    @staticmethod
    def _mode_of(byte):
        if byte >= 0x80:
            return "z80 command 0x%02X" % byte
        return "sample"

    def pcm_notes(self):
        notes = []
        for i in range(self.layout.pcm_note_count):
            address = self.layout.pcm_note_table + 4 * i
            byte = self.rom.u8(address)
            notes.append(PcmNote(i + 1, byte, self.rom.u8(address + 1),
                                 self._mode_of(byte),
                                 byte if byte < 0x80 else 0))
        return notes

    def pcm_commands(self):
        commands = []
        for i in range(self.layout.pcm_command_count):
            address = self.layout.pcm_command_table + 4 * i
            byte = self.rom.u8(address)
            commands.append(PcmCommand(i + 1, 0x92 + i, byte,
                                       self.rom.u8(address + 1),
                                       self._mode_of(byte),
                                       byte if byte < 0x80 else 0))
        return commands

    def samples(self):
        result = []
        for i in range(self.layout.sample_count):
            address = self.layout.sample_table + 16 * i
            base = self.rom.u32(address)
            length = self.rom.u32(address + 4)
            pointer = 0x8000 | (base & 0x7FFF)
            bank = ((base >> 15) | 0x80) & 0xFF
            first = min(length, 0x10000 - pointer)
            result.append(Sample(i + 1, base, length, bank, pointer, first,
                                 length - first))
        return result

    # -- command priority table ---------------------------------------

    def priority(self, command):
        if command < 1 or command > self.layout.priority_count:
            return None
        return self.rom.u8(self.layout.priority_table + command - 1)
