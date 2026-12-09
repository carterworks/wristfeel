#!/usr/bin/env python3
"""Check the PCM extraction: table, coverage, playback loop and WAV output."""

import argparse
import io
import json
import os
import shutil
import struct
import sys
import wave

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "assets"))

import pcm


class CheckError(Exception):
    pass


def fail(message):
    raise CheckError(message)


def u32(data, offset):
    return struct.unpack_from("<I", data, offset)[0]


def parse_wav(data):
    if len(data) < 12:
        fail("WAV shorter than a RIFF header")
    if data[0:4] != b"RIFF" or data[8:12] != b"WAVE":
        fail("WAV is not RIFF/WAVE")
    if u32(data, 4) != len(data) - 8:
        fail("WAV RIFF size does not match the file length")
    fmt = None
    payload = None
    offset = 12
    while offset + 8 <= len(data):
        chunk_id = data[offset:offset + 4]
        chunk_size = u32(data, offset + 4)
        body = offset + 8
        if body + chunk_size > len(data):
            fail("WAV chunk %r runs past the file" % chunk_id)
        if chunk_id == b"fmt ":
            if chunk_size != 16:
                fail("WAV fmt chunk is %d bytes, expected 16" % chunk_size)
            fmt = struct.unpack_from("<HHIIHH", data, body)
        elif chunk_id == b"data":
            payload = data[body:body + chunk_size]
        offset = body + chunk_size + (chunk_size & 1)
    if fmt is None:
        fail("WAV has no fmt chunk")
    if payload is None:
        fail("WAV has no data chunk")
    tag, channels, rate, byte_rate, block_align, bits = fmt
    return {
        "tag": tag,
        "channels": channels,
        "rate": rate,
        "byte_rate": byte_rate,
        "block_align": block_align,
        "bits": bits,
    }, payload


def expect_wav(header, rate):
    if header["tag"] != 1:
        fail("WAV format is %d, expected PCM" % header["tag"])
    if header["channels"] != 1:
        fail("WAV has %d channels, expected 1" % header["channels"])
    if header["bits"] != 8:
        fail("WAV is %d-bit, expected 8" % header["bits"])
    if header["rate"] != rate:
        fail("WAV rate %d, expected %d" % (header["rate"], rate))
    if header["byte_rate"] != rate:
        fail("WAV byte rate %d, expected %d" % (header["byte_rate"], rate))
    if header["block_align"] != 1:
        fail("WAV block align %d, expected 1" % header["block_align"])


def unit_test_wav_writer():
    for payload in (bytes([0x80, 0x81, 0x7F]), bytes([0x00, 0xFF])):
        rate = 8344
        produced = pcm.wav_bytes(payload, rate)
        header, decoded = parse_wav(produced)
        expect_wav(header, rate)
        if decoded != payload:
            fail("WAV writer lost the payload for %d bytes" % len(payload))
        with wave.open(io.BytesIO(produced), "rb") as reader:
            if reader.getnchannels() != 1 or reader.getsampwidth() != 1:
                fail("wave module reads the wrong channel/width")
            if reader.getframerate() != rate:
                fail("wave module reads the wrong rate")
            if reader.getnframes() != len(payload):
                fail("wave module reads the wrong frame count")
            if reader.readframes(reader.getnframes()) != payload:
                fail("wave module reads the wrong payload")
        pad = len(payload) & 1
        if u32(produced, 4) != len(produced) - 8:
            fail("WAV RIFF size ignores the pad byte")
        if pad and produced[-1] != 0:
            fail("WAV pad byte is not zero")


def check_coverage(records):
    ranges = []
    for record in records:
        start, end = pcm.check_record_range(record)
        ranges.append((start, end, record["index"]))
    ranges.sort()
    overlaps = []
    gaps = []
    previous_end = None
    previous_index = None
    for start, end, index in ranges:
        if previous_end is not None:
            if start < previous_end:
                overlaps.append((previous_index, index, start, previous_end))
            elif start > previous_end:
                gaps.append((previous_index, index, previous_end, start))
        previous_end = end
        previous_index = index
    covered = sum(end - start for start, end, _ in ranges)
    area = pcm.SAMPLE_AREA_END - pcm.SAMPLE_AREA_START
    if overlaps:
        fail("%d overlapping ranges, first: sample %d and %d share 0x%06X..0x%06X"
             % (len(overlaps), overlaps[0][0], overlaps[0][1],
                overlaps[0][2], overlaps[0][3]))
    return covered, area, len(gaps), len(overlaps), gaps


def check_manifest(manifest, records, rate):
    if manifest.get("record_count") != pcm.TABLE_COUNT:
        fail("manifest record_count is %r" % (manifest.get("record_count"),))
    samples = manifest.get("samples", [])
    if len(samples) != pcm.TABLE_COUNT:
        fail("manifest has %d samples, expected %d" % (len(samples), pcm.TABLE_COUNT))
    rounded = int(round(rate))
    for record, sample in zip(records, samples):
        if sample.get("index") != record["index"]:
            fail("manifest sample order differs at index %d" % record["index"])
        start, end = pcm.check_record_range(record)
        if sample.get("rom_start") != "0x%06X" % start:
            fail("manifest sample %d start differs" % record["index"])
        if sample.get("rom_end") != "0x%06X" % end:
            fail("manifest sample %d end differs" % record["index"])
        if sample.get("length") != record["length"]:
            fail("manifest sample %d length differs" % record["index"])
        if sample.get("loop") is not False:
            fail("manifest sample %d claims a loop" % record["index"])
        if abs(sample.get("rate_hz", 0) - rate) > 1e-9:
            fail("manifest sample %d rate differs" % record["index"])
        expected = record["length"] / rate
        if abs(sample.get("duration_s", 0) - expected) > 1e-9:
            fail("manifest sample %d duration differs" % record["index"])
        file_rate = int(round(sample["rate_hz"]))
        if file_rate != rounded:
            fail("manifest sample %d rate rounds differently" % record["index"])


def main(argv=None):
    parser = argparse.ArgumentParser(description="check the PCM extraction")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args(argv)

    try:
        rom = pcm.read_rom(args.rom)
        records = pcm.parse_records(rom)
        if len(records) != pcm.TABLE_COUNT:
            fail("parsed %d records, expected %d" % (len(records), pcm.TABLE_COUNT))
        reserved = [record["index"] for record in records if any(record["tail"])]
        if reserved:
            fail("reserved bytes are not zero for sample %d" % reserved[0])

        covered, area, gaps, overlaps, gap_list = check_coverage(records)

        entry = pcm.loop_analysis(rom)
        costs = {item["tstates"] for item in entry}
        if costs != {429}:
            fail("playback loop T-states are %s, expected {429}" % sorted(costs))
        rate, tstates = pcm.sample_rate(rom)
        rounded = int(round(rate))
        if not 8000 <= rounded <= 9000:
            fail("computed sample rate %d is outside 8000..9000 Hz" % rounded)

        if os.path.isdir(args.work):
            shutil.rmtree(args.work)
        manifest = pcm.build(rom, args.work)
        with open(os.path.join(args.work, "manifest.json"), "r", encoding="utf-8") as handle:
            stored = json.load(handle)
        if stored != manifest:
            fail("manifest.json does not match the built manifest")
        check_manifest(manifest, records, rate)

        unit_test_wav_writer()

        for record, sample in zip(records, manifest["samples"]):
            path = os.path.join(args.work, sample["file"])
            with open(path, "rb") as handle:
                data = handle.read()
            header, payload = parse_wav(data)
            expect_wav(header, rounded)
            if len(payload) != record["length"]:
                fail("WAV sample %d holds %d bytes, expected %d"
                     % (record["index"], len(payload), record["length"]))
            start, end = pcm.check_record_range(record)
            if payload != rom[start:end]:
                fail("WAV payload for sample %d does not match the ROM" % record["index"])

        produced = manifest["samples"]
        if len(produced) != len(records):
            fail("built %d WAVs, expected %d" % (len(produced), len(records)))
    except pcm.PcmError as error:
        print("FAIL: check-assets-pcm %s" % error)
        return 1
    except CheckError as error:
        print("FAIL: check-assets-pcm %s" % error)
        return 1

    print("table records=%d reserved_zero=%d" % (len(records), len(records) - len(reserved)))
    print("coverage bytes=%d area=%d gaps=%d overlaps=%d"
          % (covered, area, gaps, overlaps))
    for previous, current, gap_start, gap_end in gap_list:
        print("gap between sample %d and %d: 0x%06X..0x%06X"
              % (previous, current, gap_start, gap_end))
    print("playback loops=%d tstates=%d rate=%.2f Hz" % (len(entry), tstates, rate))
    print("wav files=%d headers=ok payload=ok wav_writer=ok" % len(produced))
    print("manifest samples=%d" % len(stored["samples"]))
    print("PASS: check-assets-pcm samples=%d bytes=%d" % (len(records), covered))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
