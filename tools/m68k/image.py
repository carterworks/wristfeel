"""The 24-bit address space the static analysis works on.

The 68000 masks every address to 24 bits, so `jmp $9000.w` (which the decoder
reports as 0xFFFF9000) and `jmp $FF9000.l` are the same place.  An Image keeps
one flat 16 MiB bytearray so the existing `decode(rom, addr)` can be pointed at
any segment, plus the segment list needed to tell code from holes.
"""

ADDRESS_SPACE = 0x1000000
ADDRESS_MASK = ADDRESS_SPACE - 1


def mask(addr):
    return addr & ADDRESS_MASK


class Segment:
    __slots__ = ("base", "data", "name")

    def __init__(self, base, data, name):
        self.base = mask(base)
        self.data = bytes(data)
        self.name = name

    @property
    def end(self):
        return self.base + len(self.data)

    def __len__(self):
        return len(self.data)

    def __repr__(self):
        return "Segment(0x%06X, %d, %r)" % (self.base, len(self.data), self.name)


class Image:
    def __init__(self):
        self.flat = bytearray(ADDRESS_SPACE)
        self.segments = []

    @classmethod
    def from_rom(cls, path):
        with open(path, "rb") as handle:
            data = handle.read()
        image = cls()
        image.add_segment(0, data, "rom")
        return image

    def add_segment(self, base, data, name):
        base = mask(base)
        data = bytes(data)
        if base + len(data) > ADDRESS_SPACE:
            raise ValueError(
                "segment %r at 0x%06X does not fit in the 24-bit address space"
                % (name, base)
            )
        for segment in self.segments:
            if base < segment.end and segment.base < base + len(data):
                raise ValueError(
                    "segment %r at 0x%06X overlaps segment %r at 0x%06X"
                    % (name, base, segment.name, segment.base)
                )
        self.flat[base:base + len(data)] = data
        segment = Segment(base, data, name)
        self.segments.append(segment)
        return segment

    def segment_of(self, addr):
        addr = mask(addr)
        for segment in self.segments:
            if segment.base <= addr < segment.end:
                return segment
        return None

    def contains(self, addr):
        return self.segment_of(addr) is not None

    def contains_range(self, addr, length):
        addr = mask(addr)
        segment = self.segment_of(addr)
        return segment is not None and addr + length <= segment.end

    def read(self, addr, size):
        addr = mask(addr)
        if not self.contains_range(addr, size):
            return None
        value = 0
        for offset in range(size):
            value = (value << 8) | self.flat[addr + offset]
        return value

    def read_long(self, addr):
        return self.read(addr, 4)

    def read_word(self, addr):
        return self.read(addr, 2)

    def rom_size(self):
        for segment in self.segments:
            if segment.base == 0:
                return len(segment.data)
        return 0
