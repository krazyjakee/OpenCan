"""Pure-stdlib OpenCan icon generation tests."""
import pathlib
import struct
import sys
import unittest
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import icon_gen


def decode_rgba_png(data: bytes):
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    offset = 8
    width = height = None
    idat = bytearray()
    seen_iend = False
    while offset < len(data):
        length = struct.unpack_from(">I", data, offset)[0]
        tag = data[offset + 4:offset + 8]
        payload = data[offset + 8:offset + 8 + length]
        crc = struct.unpack_from(">I", data, offset + 8 + length)[0]
        assert (zlib.crc32(tag + payload) & 0xFFFFFFFF) == crc
        offset += 12 + length
        if tag == b"IHDR":
            width, height, depth, color_type, comp, flt, interlace = struct.unpack(">IIBBBBB", payload)
            assert (depth, color_type, comp, flt, interlace) == (8, 6, 0, 0, 0)
        elif tag == b"IDAT":
            idat.extend(payload)
        elif tag == b"IEND":
            assert length == 0
            seen_iend = True
    assert seen_iend and offset == len(data)
    raw = zlib.decompress(bytes(idat))
    stride = width * 4
    assert len(raw) == height * (stride + 1)
    pixels = bytearray()
    for row in range(height):
        start = row * (stride + 1)
        assert raw[start] == 0
        pixels.extend(raw[start + 1:start + 1 + stride])
    return width, height, bytes(pixels)


class IconGenTests(unittest.TestCase):
    def test_png_renders_rounded_purple_tile_with_pink_worm_and_dark_eye(self):
        data = icon_gen.png_bytes(64)
        self.assertEqual(data, icon_gen.png_bytes(64))
        width, height, pixels = decode_rgba_png(data)
        self.assertEqual((width, height), (64, 64))

        def at(x, y):
            index = (y * width + x) * 4
            return tuple(pixels[index:index + 4])

        self.assertEqual(at(0, 0)[3], 0, "rounded corners are transparent")
        self.assertEqual(at(63, 63)[3], 0, "all four rounded corners are transparent")
        worm = at(29, 37)
        self.assertEqual(worm[3], 255)
        self.assertGreater(worm[0], worm[1])
        self.assertGreater(worm[0], worm[2])
        background = at(8, 24)
        self.assertEqual(background[3], 255)
        self.assertGreater(background[2], background[0])
        self.assertGreater(background[2], background[1])
        eye = at(54, 24)
        self.assertEqual(eye[3], 255)
        self.assertLess(eye[0], 60)
        self.assertLess(eye[1], 60)
        self.assertLess(eye[2], 100)

    def test_invalid_png_sizes_are_rejected(self):
        for bad in (0, -16, 2048, True, "64"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                icon_gen.png_bytes(bad)

    def test_ico_contains_deterministic_multi_size_dib_and_png_frames(self):
        data = icon_gen.ico_bytes()
        self.assertEqual(data, icon_gen.ico_bytes())
        reserved, kind, count = struct.unpack_from("<HHH", data, 0)
        self.assertEqual((reserved, kind, count), (0, 1, len(icon_gen.ICO_SIZES)))
        seen_sizes = []
        for index in range(count):
            width, height, colors, zero, planes, bpp, size, offset = struct.unpack_from(
                "<BBBBHHII", data, 6 + index * 16
            )
            self.assertEqual((colors, zero, planes, bpp), (0, 0, 1, 32))
            actual_size = 256 if width == 0 else width
            self.assertEqual(actual_size, 256 if height == 0 else height)
            seen_sizes.append(actual_size)
            frame = data[offset:offset + size]
            self.assertEqual(len(frame), size)
            if actual_size >= 256:
                self.assertTrue(frame.startswith(b"\x89PNG\r\n\x1a\n"))
                self.assertEqual(frame, icon_gen.png_bytes(256))
            else:
                header_size, bmp_w, bmp_h, bmp_planes, bmp_bpp = struct.unpack_from("<IiiHH", frame, 0)
                self.assertEqual((header_size, bmp_w, bmp_h, bmp_planes, bmp_bpp),
                                 (40, actual_size, actual_size * 2, 1, 32))
        self.assertEqual(tuple(seen_sizes), icon_gen.ICO_SIZES)

    def test_icns_contains_deterministic_png_backed_ic07_and_ic08_blocks(self):
        data = icon_gen.icns_bytes()
        self.assertEqual(data, icon_gen.icns_bytes())
        self.assertEqual(data[:4], b"icns")
        total, = struct.unpack_from(">I", data, 4)
        self.assertEqual(total, len(data))
        offset = 8
        blocks = {}
        while offset < len(data):
            ostype = data[offset:offset + 4]
            length, = struct.unpack_from(">I", data, offset + 4)
            payload = data[offset + 8:offset + length]
            blocks[ostype] = payload
            offset += length
        self.assertEqual(offset, len(data))
        self.assertEqual(set(blocks), {b"ic07", b"ic08"})
        self.assertEqual(blocks[b"ic07"], icon_gen.png_bytes(128))
        self.assertEqual(blocks[b"ic08"], icon_gen.png_bytes(256))

    def test_svg_reads_owned_repository_artwork(self):
        data = icon_gen.svg_bytes()
        self.assertTrue(data.lstrip().startswith(b"<svg"))
        self.assertEqual(data, (icon_gen.REPO / icon_gen.SVG_PATH).read_bytes())


if __name__ == "__main__":
    unittest.main()
