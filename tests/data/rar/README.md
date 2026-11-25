# RAR test archives

Copied unmodified from the `tests/fixtures/` folder of the `rars` crate 0.13.1
(https://github.com/bitplane/rars). Its `tests/fixtures/LICENSES.md` lists them
among the files made for that project, with synthetic payloads, archived by a
real RAR encoder or by rars, and released under the Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0).

| File | Made by | Contents |
|---|---|---|
| `multifile.rar` | RAR 5 | `hello.txt`, `tiny.txt`, `random_4k.bin`, stored |
| `password_aes.rar` | RAR 5, password `password` | `hello.txt`, AES-256 |
| `multivol.part1.rar` … `part3.rar` | RAR 5 | a three-part set with new-style names |
| `compressed_text_rar300.rar` | RAR 3.00 | `text.txt`, compressed, CRC32 `6a0d746d` |
| `stored_multivol_rar300.rar`, `.r00` … `.r02` | RAR 3.00 | `stored-volume.txt` over four old-style parts, CRC32 `4a832ebd` |
| `rar4_password.rar` | RAR 3.93, password `password` | `file1.txt` containing `file1\n`, AES-128 |
| `solid.rar` | RAR 5 | a small solid archive |
| `solid_multivol.part01.rar` … `part06.rar` | RAR 5 | a solid six-part set |
| `solid_rar300.rar` | RAR 3.00 | a solid archive reusing its tables |
| `rar4_header_encrypted.rar` | RAR 3.93, password `password`, names encrypted too | `file1.txt` containing `file1\n` |
