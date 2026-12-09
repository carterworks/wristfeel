import os
import struct
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "sound"))

from sound_data import (  # noqa: E402
    FM, PCM, PSG, Layout, Rom, SequenceWalker, SoundData,
)


def image(size=0x4000):
    return bytearray(size)


def put_u8(data, address, value):
    data[address] = value & 0xFF


def put_u16(data, address, value):
    data[address] = (value >> 8) & 0xFF
    data[address + 1] = value & 0xFF


def put_u32(data, address, value):
    put_u16(data, address, (value >> 16) & 0xFFFF)
    put_u16(data, address + 2, value & 0xFFFF)


def song_layout(**overrides):
    values = dict(
        song_table=0x0100, song_count=1,
        effect_table=0x0200, effect_count=1,
        priority_table=0x0300, priority_count=0xCC,
        pcm_note_table=0x0320, pcm_note_count=2,
        pcm_command_table=0x0330, pcm_command_count=2,
        sample_table=0x0340, sample_count=1,
        fm_fnum_table=0x0360, fm_fnum_count=12,
        psg_divider_table=0x0380, psg_divider_count=69,
        song_fm_specs=0x03C0, song_psg_specs=0x03C8,
    )
    values.update(overrides)
    return Layout(**values)


def song_image():
    data = image()
    layout = song_layout()
    put_u32(data, layout.song_table, 0x1000)
    put_u8(data, layout.song_fm_specs + 0, 0x10)
    put_u8(data, layout.song_fm_specs + 1, 0x11)
    put_u8(data, layout.song_fm_specs + 2, 0x00)
    put_u8(data, layout.song_psg_specs + 0, 0x80)
    put_u16(data, 0x1000, 0x0200)
    put_u8(data, 0x1002, 3)
    put_u8(data, 0x1003, 1)
    put_u8(data, 0x1004, 2)
    put_u8(data, 0x1005, 0x40)
    put_u16(data, 0x1006, 0x0100)
    put_u8(data, 0x1008, 0x00)
    put_u8(data, 0x1009, 0x10)
    put_u16(data, 0x100A, 0x0110)
    put_u8(data, 0x100C, 0xFF)
    put_u8(data, 0x100D, 0x08)
    put_u16(data, 0x100E, 0x0130)
    put_u8(data, 0x1010, 0x00)
    put_u8(data, 0x1011, 0x0F)
    put_u16(data, 0x1012, 0x0120)
    put_u8(data, 0x1014, 0x00)
    put_u8(data, 0x1015, 0x0C)
    sequence = bytes([
        0x85, 0x03, 0x80, 0x02, 0xEF, 0x04, 0xE0, 0x40, 0xF2,
    ])
    data[0x1100:0x1100 + len(sequence)] = sequence
    loop = bytes([0x81, 0x01, 0xF6, 0xFF, 0xFB])
    data[0x1110:0x1110 + len(loop)] = loop
    fm = bytes([0x85, 0x02, 0xF2])
    data[0x1130:0x1130 + len(fm)] = fm
    psg = bytes([0xC0, 0x02, 0xF2])
    data[0x1120:0x1120 + len(psg)] = psg
    return data, layout


class SongTests(unittest.TestCase):
    def test_header_and_channels(self):
        data, layout = song_image()
        sound = SoundData(Rom(data, layout))
        song = sound.song(1)
        self.assertEqual(song.address, 0x1000)
        self.assertEqual(song.instrument_table, 0x1200)
        self.assertEqual((song.fm_channels, song.psg_channels), (3, 1))
        self.assertEqual(song.multiplier, 2)
        self.assertEqual(song.tempo, 0x40)
        self.assertEqual([c.kind for c in song.channels],
                         [PCM, PCM, FM, PSG])
        self.assertEqual([c.address for c in song.channels],
                         [0x1100, 0x1110, 0x1130, 0x1120])
        self.assertEqual([c.spec for c in song.channels],
                         [0x10, 0x11, 0x00, 0x80])
        self.assertEqual([c.transpose for c in song.channels],
                         [0, -1, 0, 0])
        self.assertEqual([c.volume for c in song.channels],
                         [0x10, 0x08, 0x0F, 0x0C])
        first = song.channels[0].sequence
        self.assertEqual(first.ticks, 10)
        self.assertEqual(first.commands, 5)
        self.assertEqual((first.notes, first.rests), (0, 1))
        self.assertEqual(dict(first.samples), {5: 1})
        self.assertEqual(dict(first.instruments), {4: 1})
        self.assertEqual(first.end, "stop")
        loop = song.channels[1].sequence
        self.assertEqual(loop.end, "loop")
        self.assertEqual(loop.ticks, 2)
        fm = song.channels[2].sequence
        self.assertEqual(fm.notes, 1)
        self.assertEqual(fm.ticks, 4)
        psg = song.channels[3].sequence
        self.assertEqual(psg.notes, 1)
        self.assertEqual(psg.ticks, 4)
        self.assertEqual(song.ticks, 10)
        self.assertEqual(dict(song.instruments), {4: 1})

    def test_duration_multiplier_and_zero(self):
        data = image()
        layout = song_layout()
        self.assertEqual(
            SequenceWalker(Rom(data, layout), 0x2000, FM, 1)._duration(0), 256)
        self.assertEqual(
            SequenceWalker(Rom(data, layout), 0x2000, FM, 1)._duration(0x40),
            0x40)
        self.assertEqual(
            SequenceWalker(Rom(data, layout), 0x2000, FM, 3)._duration(0x40),
            0xC0)
        self.assertEqual(
            SequenceWalker(Rom(data, layout), 0x2000, FM, 4)._duration(0x50),
            0x40)

    def test_omitted_duration_keeps_last(self):
        data, layout = song_image()
        data[0x1300:0x1307] = bytes([0x03, 0x85, 0xE7, 0x85, 0x04, 0xF2, 0x00])
        sequence = SequenceWalker(Rom(data, layout), 0x1300, FM).walk()
        self.assertEqual(sequence.ticks, 3 + 3 + 4)
        self.assertEqual((sequence.notes, sequence.end), (2, "stop"))

    def test_omitted_first_duration_is_256(self):
        data, layout = song_image()
        data[0x1310:0x1314] = bytes([0x85, 0xE7, 0xF2, 0x00])
        sequence = SequenceWalker(Rom(data, layout), 0x1310, FM).walk()
        self.assertEqual(sequence.ticks, 256)

    def test_call_and_return(self):
        data, layout = song_image()
        data[0x1320:0x1324] = bytes([0xF8, 0x00, 0x0D, 0xF2])
        data[0x1330:0x1334] = bytes([0x85, 0x01, 0xF9, 0x00])
        sequence = SequenceWalker(Rom(data, layout), 0x1320, FM).walk()
        self.assertEqual(sequence.end, "stop")
        self.assertEqual(sequence.ticks, 1)
        self.assertEqual(sequence.commands, 4)
        self.assertEqual(sequence.notes, 1)

    def test_loop_counter(self):
        data, layout = song_image()
        data[0x1330:0x1338] = bytes([
            0x85, 0x01,
            0xF7, 0x00, 0x03, 0xFF, 0xFB,
            0xF2, 0x00,
        ])
        sequence = SequenceWalker(Rom(data, layout), 0x1330, FM).walk()
        self.assertEqual(sequence.end, "stop")
        self.assertEqual(sequence.ticks, 1)
        self.assertEqual(sequence.commands, 1 + 3 + 1)

    def test_region_conditional_jump(self):
        data, layout = song_image()
        data[0x1340:0x134A] = bytes([
            0xFF, 0x07, 0x00, 0x02,
            0xFF, 0xEE,
            0x85, 0x01, 0xF2, 0x00,
        ])
        taken = SequenceWalker(Rom(data, layout), 0x1340, FM,
                               region=1).walk()
        self.assertEqual(taken.end, "stop")
        self.assertEqual(taken.ticks, 1)
        not_taken = SequenceWalker(Rom(data, layout), 0x1340, FM,
                                   region=0).walk()
        self.assertEqual(not_taken.end, "unknown command")
        self.assertEqual(not_taken.unknown[0].address, 0x1345)

    def test_every_command_parameter_is_consumed(self):
        data, layout = song_image()
        body = bytes([
            0xE0, 0x40, 0xE1, 0x05, 0xE2, 0x01, 0xE3,
            0xE4, 0x01, 0x02, 0x01, 0x03, 0x01,
            0xE5, 0x01, 0x02, 0xE6, 0x01, 0xE7,
            0xE8, 0x05, 0xE9, 0x68, 0x30,
            0xEA, 0x20, 0x00, 0xEB, 0x02, 0xEC, 0x01,
            0xED, 0x22, 0x40, 0xEE, 0x05, 0x10, 0xEF, 0x03,
            0xF0, 0x01, 0x02, 0x03, 0x04, 0xF1, 0x00, 0x00,
            0xF3, 0xE7, 0xF4, 0x01, 0xF5, 0x02,
            0xFA, 0x01, 0xFB, 0x02, 0xFC, 0xFD,
            0xFE, 0x01, 0x00, 0x02, 0x03,
            0xFF, 0x00, 0x11, 0x22, 0x33, 0x44,
            0xFF, 0x01, 0x00, 0xFF, 0x02, 0x02,
            0xFF, 0x03, 0x01, 0x02, 0xFF, 0x04,
            0xFF, 0x05, 0x03, 0xFF, 0x06, 0x04,
            0x85, 0x01, 0xF2,
        ])
        data[0x1400:0x1400 + len(body)] = body
        sequence = SequenceWalker(Rom(data, layout), 0x1400, FM).walk()
        self.assertEqual(sequence.unknown, [])
        self.assertEqual(sequence.end, "stop")
        self.assertEqual(sequence.ticks, 2)
        self.assertEqual(sequence.notes, 1)
        self.assertEqual(sequence.commands, 26 + 7 + 2)
        self.assertEqual(dict(sequence.instruments), {3: 1})

    def test_unknown_subcommand_reports_its_address(self):
        data, layout = song_image()
        data[0x1500:0x1505] = bytes([0xE0, 0x40, 0xFF, 0x0A, 0xF2])
        sequence = SequenceWalker(Rom(data, layout), 0x1500, FM).walk()
        self.assertEqual(sequence.end, "unknown command")
        self.assertEqual(len(sequence.unknown), 1)
        self.assertEqual(sequence.unknown[0].address, 0x1503)
        self.assertIn("0x0A", sequence.unknown[0].reason)

    def test_jump_outside_the_image_reports_address(self):
        data, layout = song_image()
        data[0x1510:0x1515] = bytes([0x85, 0x01, 0xF6, 0x7F, 0xFF])
        sequence = SequenceWalker(Rom(data, layout), 0x1510, FM).walk()
        self.assertEqual(sequence.end, "invalid")
        self.assertEqual(sequence.unknown[0].address, 0x9514)


class EffectTests(unittest.TestCase):
    def test_effect_record(self):
        data = image()
        layout = song_layout(effect_table=0x2000, effect_count=2)
        put_u32(data, layout.effect_table, 0x2100)
        put_u32(data, layout.effect_table + 4, 0x2200)
        put_u16(data, 0x2100, 0x0020)
        put_u8(data, 0x2102, 2)
        put_u8(data, 0x2103, 2)
        put_u8(data, 0x2104, 0x80)
        put_u8(data, 0x2105, 0x04)
        put_u16(data, 0x2106, 0x0040)
        put_u8(data, 0x2108, 0x00)
        put_u8(data, 0x2109, 0x12)
        put_u8(data, 0x210A, 0x80)
        put_u8(data, 0x210B, 0xC0)
        put_u16(data, 0x210C, 0x0050)
        put_u8(data, 0x210E, 0xE8)
        put_u8(data, 0x210F, 0x04)
        data[0x2140:0x2144] = bytes([0x85, 0x02, 0xF2, 0x00])
        data[0x2150:0x2153] = bytes([0x90, 0x01, 0xF2])
        sound = SoundData(Rom(data, layout))
        effect = sound.effect(1)
        self.assertEqual(effect.address, 0x2100)
        self.assertEqual(effect.command, 0x20)
        self.assertEqual(effect.instrument_table, 0x2120)
        self.assertEqual(effect.multiplier, 2)
        self.assertEqual([c.kind for c in effect.channels], [FM, PSG])
        self.assertEqual([c.address for c in effect.channels],
                         [0x2140, 0x2150])
        self.assertEqual([c.spec for c in effect.channels], [0x04, 0xC0])
        self.assertEqual(effect.channels[0].sequence.ticks, 4)
        self.assertEqual(effect.channels[1].sequence.ticks, 2)
        self.assertEqual(effect.ticks, 4)

    def test_effect_channel_count(self):
        data = image()
        layout = song_layout(effect_table=0x2000, effect_count=1)
        put_u32(data, layout.effect_table, 0x2100)
        put_u16(data, 0x2100, 0x0008)
        put_u8(data, 0x2102, 1)
        put_u8(data, 0x2103, 3)
        for position, spec in enumerate((0x02, 0x05, 0xA0)):
            base = 0x2104 + 6 * position
            put_u8(data, base, 0x80)
            put_u8(data, base + 1, spec)
            put_u16(data, base + 2, 0x0040)
            put_u16(data, base + 4, 0)
        data[0x2140:0x2142] = bytes([0x80, 0x01])
        data[0x2142] = 0xF2
        effect = SoundData(Rom(data, layout)).effect(1)
        self.assertEqual(len(effect.channels), 3)
        self.assertEqual([c.kind for c in effect.channels], [FM, FM, PSG])


class PcmTableTests(unittest.TestCase):
    def test_pcm_note_and_command_tables(self):
        data = image()
        layout = song_layout()
        records = [(0x81, 0x30), (0x01, 0x40)]
        for index, (byte, priority) in enumerate(records):
            base = layout.pcm_note_table + 4 * index
            put_u8(data, base, byte)
            put_u8(data, base + 1, priority)
            put_u8(data, base + 2, 1)
        for index, (byte, priority) in enumerate(((0x03, 0x50), (0x04, 0x40))):
            base = layout.pcm_command_table + 4 * index
            put_u8(data, base, byte)
            put_u8(data, base + 1, priority)
        sound = SoundData(Rom(data, layout))
        notes = sound.pcm_notes()
        self.assertEqual([n.byte for n in notes], [0x81, 0x01])
        self.assertEqual([n.mode for n in notes],
                         ["z80 command 0x81", "sample"])
        self.assertEqual([n.descriptor for n in notes], [0, 1])
        commands = sound.pcm_commands()
        self.assertEqual([c.command for c in commands], [0x92, 0x93])
        self.assertEqual([c.descriptor for c in commands], [3, 4])

    def test_sample_mailbox_fields(self):
        data = image()
        layout = song_layout(sample_table=0x3000, sample_count=2)
        put_u32(data, 0x3000, 0xDDB7A)
        put_u32(data, 0x3004, 0x6EB)
        put_u32(data, 0x3010, 0x11A1B5)
        put_u32(data, 0x3014, 0x10000)
        sound = SoundData(Rom(data, layout))
        first, second = sound.samples()
        self.assertEqual((first.address, first.length), (0xDDB7A, 0x6EB))
        self.assertEqual(first.bank, 0x9B)
        self.assertEqual(first.pointer, 0xDB7A)
        self.assertEqual(first.first_block, 0x6EB)
        self.assertEqual(first.remaining, 0)
        second_pointer = 0x8000 | (0x11A1B5 & 0x7FFF)
        self.assertEqual(second.first_block, 0x10000 - second_pointer)
        self.assertEqual(second.first_block + second.remaining,
                         second.length)

    def test_priority_table(self):
        data = image()
        layout = song_layout()
        put_u8(data, layout.priority_table + 0, 0x70)
        put_u8(data, layout.priority_table + 1, 0x80)
        sound = SoundData(Rom(data, layout))
        self.assertEqual(sound.priority(1), 0x70)
        self.assertEqual(sound.priority(2), 0x80)
        self.assertIsNone(sound.priority(0))
        self.assertIsNone(sound.priority(0xCD))


class RealRomTests(unittest.TestCase):
    def test_real_rom_walks_every_song_and_effect(self):
        path = os.path.join(ROOT, "rom", "ristar.md")
        if not os.path.exists(path):
            self.skipTest("rom/ristar.md not present")
        sound = SoundData(Rom.from_file(path))
        songs = sound.songs()
        effects = sound.effects()
        self.assertEqual(len(songs), 34)
        self.assertEqual(len(effects), 121)
        self.assertEqual([song.index for song in songs], list(range(1, 35)))
        for song in songs:
            self.assertEqual(len(song.channels), 10)
            for channel in song.channels:
                self.assertTrue(channel.sequence.end,
                                "song %d channel %d did not end"
                                % (song.index, channel.index))
                self.assertEqual(channel.sequence.unknown, [],
                                 "song %d channel %d: %s"
                                 % (song.index, channel.index,
                                    channel.sequence.unknown))
        for effect in effects:
            self.assertGreaterEqual(len(effect.channels), 1)
            for channel in effect.channels:
                self.assertTrue(channel.sequence.end)
                self.assertEqual(channel.sequence.unknown, [],
                                 "effect %d: %s"
                                 % (effect.index, channel.sequence.unknown))
        self.assertEqual(songs[0].address, 0x0CDBF4)
        self.assertEqual(effects[0].address, 0x0CA4DA)


if __name__ == "__main__":
    unittest.main()
