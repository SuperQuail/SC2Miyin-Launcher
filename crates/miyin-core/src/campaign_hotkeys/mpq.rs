//! 星际地图 / 模组内的只读查询。只访问标准表和指定成员，不枚举、释放或改写归档。
//! 格式约定见 https://www.zezula.net/en/mpq/mpqformat.html 。

use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use bzip2::read::BzDecoder;
use flate2::read::ZlibDecoder;

const EXISTS: u32 = 0x8000_0000;
const SINGLE: u32 = 0x0100_0000;
const COMPRESSED: u32 = 0x200;
const UNSUPPORTED: u32 = 0x100 | 0x1_0000 | 0x10_0000; // implode、加密成员、增量补丁
const MAX_ENTRIES: usize = 1 << 20;
pub(crate) const MAX_MEMBER: usize = 16 << 20;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

// MPQ 的固定查表常量。文件名使用大写 ASCII 和反斜杠。
const LOOKUP: [u32; 1280] = {
    let mut table = [0; 1280];
    let mut seed = 0x10_0001;
    let mut i = 0;
    while i < 256 {
        let mut j = i;
        while j < table.len() {
            seed = (seed * 125 + 3) % 0x2a_aaab;
            let high = seed << 16;
            seed = (seed * 125 + 3) % 0x2a_aaab;
            table[j] = high | (seed & 0xffff);
            j += 256;
        }
        i += 1;
    }
    table
};

fn hash(name: &str, kind: usize) -> u32 {
    let (mut a, mut b) = (0x7fed_7fedu32, 0xeeee_eeeeu32);
    for byte in name.bytes() {
        let c = byte.to_ascii_uppercase();
        a = LOOKUP[kind * 256 + c as usize] ^ a.wrapping_add(b);
        b = b
            .wrapping_mul(33)
            .wrapping_add(a)
            .wrapping_add(c as u32 + 3);
    }
    a
}

fn unpack_table(raw: &[u8], mut key: u32) -> Vec<[u32; 4]> {
    let mut seed = 0xeeee_eeeeu32;
    raw.chunks_exact(16)
        .map(|chunk| {
            std::array::from_fn(|i| {
                seed = seed.wrapping_add(LOOKUP[1024 + (key & 255) as usize]);
                let word = word_at(chunk, i * 4) ^ key.wrapping_add(seed);
                key = ((!key << 21).wrapping_add(0x1111_1111)) | (key >> 11);
                seed = seed.wrapping_mul(33).wrapping_add(word).wrapping_add(3);
                word
            })
        })
        .collect()
}

// 只在已按固定长度读完的头部、表项和扇区索引中取值。
fn word_at(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]])
}

fn read_at(file: &mut File, offset: u64, size: usize) -> io::Result<Vec<u8>> {
    if offset.saturating_add(size as u64) > file.metadata()?.len() {
        return Err(invalid("MPQ 数据越界"));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0; size];
    file.read_exact(&mut buf)?;
    Ok(buf)
}

pub(crate) struct Archive {
    file: File,
    start: u64,
    sector: usize,
    hashes: Vec<[u32; 4]>,
    blocks: Vec<[u32; 4]>,
}

impl Archive {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut header = read_at(&mut file, 0, 32)?;
        let mut start = 0;
        if header.starts_with(b"MPQ\x1b") {
            start = word_at(&header, 8) as u64;
            header = read_at(&mut file, start, 32)?;
        }
        if !header.starts_with(b"MPQ\x1a") || word_at(&header, 4) < 32 {
            return Err(invalid("无法识别 MPQ 文件头"));
        }
        let version = u16::from_le_bytes([header[12], header[13]]);
        let shift = u16::from_le_bytes([header[14], header[15]]);
        if version > 3 || shift > 15 {
            return Err(invalid("不支持的 MPQ 版本或扇区大小"));
        }
        if version > 0 {
            let extra = read_at(&mut file, start + 32, 12)?;
            if extra.iter().any(|&byte| byte != 0) {
                return Err(invalid("不支持 MPQ 扩展偏移表"));
            }
        }
        let mut table = |i, name| {
            let count = word_at(&header, i + 8) as usize;
            if count == 0 || count > MAX_ENTRIES {
                return Err(invalid("MPQ 索引大小异常"));
            }
            let pos = start + u64::from(word_at(&header, i));
            let bytes = read_at(&mut file, pos, count * 16)?;
            Ok(unpack_table(&bytes, hash(name, 3)))
        };
        Ok(Self {
            hashes: table(16, "(hash table)")?,
            blocks: table(20, "(block table)")?,
            file,
            start,
            sector: 512 << shift,
        })
    }

    fn block(&self, name: &str) -> Option<[u32; 4]> {
        let first = hash(name, 0) as usize % self.hashes.len();
        let pair = (hash(name, 1), hash(name, 2));
        for &[a, b, _, index] in self.hashes[first..].iter().chain(&self.hashes[..first]) {
            if index == u32::MAX {
                break;
            }
            if index != u32::MAX - 1 && (a, b) == pair {
                return self.blocks.get(index as usize).copied();
            }
        }
        None
    }

    pub(crate) fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let Some([pos, packed, size, flags]) = self.block(name) else {
            return Ok(None);
        };
        if flags & EXISTS == 0 || size == 0 {
            return Ok(None);
        }
        let (packed, size) = (packed as usize, size as usize);
        if flags & UNSUPPORTED != 0 || packed > MAX_MEMBER || size > MAX_MEMBER {
            return Err(invalid("不支持的 MPQ 成员或表文件过大"));
        }
        let data = read_at(&mut self.file, self.start + u64::from(pos), packed)?;
        if flags & COMPRESSED == 0 {
            if data.len() != size {
                return Err(invalid("MPQ 成员长度不符"));
            }
            return Ok(Some(data));
        }
        let mut decoded = Vec::with_capacity(size);
        if flags & SINGLE != 0 {
            decode(&data, size, &mut decoded)?;
        } else {
            let count = size.div_ceil(self.sector);
            let table_len = (count + 1) * 4;
            if data.len() < table_len || (word_at(&data, 0) as usize) < table_len {
                return Err(invalid("MPQ 扇区索引异常"));
            }
            for i in 0..count {
                let begin = word_at(&data, i * 4) as usize;
                let end = word_at(&data, (i + 1) * 4) as usize;
                let part = data
                    .get(begin..end)
                    .ok_or_else(|| invalid("MPQ 扇区越界"))?;
                decode(part, self.sector.min(size - decoded.len()), &mut decoded)?;
            }
        }
        Ok(Some(decoded))
    }
}

fn decode(data: &[u8], size: usize, out: &mut Vec<u8>) -> io::Result<()> {
    if data.len() == size {
        out.extend_from_slice(data);
        return Ok(());
    }
    let limit = size as u64 + 1;
    let before = out.len();
    match data {
        [2, bytes @ ..] => ZlibDecoder::new(bytes).take(limit).read_to_end(out)?,
        [16, bytes @ ..] => BzDecoder::new(bytes).take(limit).read_to_end(out)?,
        _ => return Err(invalid("不支持的 MPQ 压缩方式")),
    };
    if out.len() - before != size {
        return Err(invalid("MPQ 解压长度不符"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{campaign_hotkeys::campaign_units, hotkeys};
    use std::io::Write;

    const UNITS: &str = r"Base.SC2Data\GameData\UnitData.xml";
    const KEYS: &str = r"zhCN.SC2Data\LocalizedData\GameHotkeys.txt";

    // 自造一个没有 (listfile) 的小包，打包端从明文表项计算状态。
    fn table(entries: &[[u32; 4]], mut key: u32) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut state = 0xeeee_eeeeu32;
        for &value in entries.iter().flatten() {
            state = state.wrapping_add(LOOKUP[1024 + (key & 255) as usize]);
            buf.extend_from_slice(&(value ^ key.wrapping_add(state)).to_le_bytes());
            state = state.wrapping_mul(33).wrapping_add(value).wrapping_add(3);
            key = ((!key << 21).wrapping_add(0x1111_1111)) | (key >> 11);
        }
        buf
    }

    fn fixture(second_member: &str) -> Vec<u8> {
        let xml = format!(
            "<Catalog><!--{}--><CUnit id='Test'><LayoutButtons Face='Fire' Type='AbilCmd' Column='3'/>\
              <LayoutButtons Face='Hidden' Type='Passive'/>\
              <!--<LayoutButtons Face='Hidden'/>--></CUnit></Catalog>",
            "x".repeat(512)
        );
        let keys = format!(
            "\u{feff}Button/Hotkey/Fire=Q\r\nButton/Hotkey/Hidden=B\r\n;{}",
            "y".repeat(200)
        );
        let mut compressed =
            flate2::write::ZlibEncoder::new(vec![2], flate2::Compression::default());
        compressed.write_all(xml.as_bytes()).unwrap();
        let first = compressed.finish().unwrap();
        let mut compressed = bzip2::write::BzEncoder::new(vec![16], bzip2::Compression::fast());
        compressed.write_all(keys.as_bytes()).unwrap();
        let sector = compressed.finish().unwrap();
        let mut second = Vec::from(8u32.to_le_bytes());
        second.extend_from_slice(&(8 + sector.len() as u32).to_le_bytes());
        second.extend(sector);

        let mut index = [[u32::MAX; 4]; 4];
        for (n, name) in [UNITS, second_member].iter().enumerate() {
            let mut i = hash(name, 0) as usize % 4;
            while index[i][3] != u32::MAX {
                i = (i + 1) % 4;
            }
            index[i] = [hash(name, 1), hash(name, 2), 0, n as u32];
        }
        let blocks = [
            [
                128,
                first.len() as u32,
                xml.len() as u32,
                EXISTS | SINGLE | COMPRESSED,
            ],
            [
                128 + first.len() as u32,
                second.len() as u32,
                keys.len() as u32,
                EXISTS | COMPRESSED,
            ],
        ];
        let size = 128 + first.len() as u32 + second.len() as u32;
        let mut buf = b"MPQ\x1a".to_vec();
        for word in [32, size, 3 << 16, 32, 96, 4, 2] {
            buf.extend_from_slice(&word.to_le_bytes());
        }
        buf.extend(table(&index, 0xc3af_3770));
        buf.extend(table(&blocks, 0xec83_b3a3));
        buf.extend(first);
        buf.extend(second);
        buf
    }

    #[test]
    fn packed_tables_are_read_without_extracting_or_modifying_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Test.SC2Mod");
        let data = fixture(KEYS);
        std::fs::write(&path, &data).unwrap();
        let units = campaign_units(dir.path()).unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].group, "Test");
        assert_eq!(units[0].commands.len(), 1);
        assert_eq!(units[0].commands[0].slot, 3);
        assert_eq!(units[0].commands[0].key, "Q");
        let keys = hotkeys::campaign_entries(dir.path()).unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].button, "Fire");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read(path).unwrap(), data);
    }

    #[test]
    fn active_command_in_mpq_without_a_key_table_is_editable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("NoKeys.SC2Mod");
        std::fs::write(&path, fixture("Other.txt")).unwrap();
        let units = campaign_units(dir.path()).unwrap();
        assert_eq!(units[0].commands.len(), 1);
        assert!(units[0].commands[0].missing_default);
        assert!(hotkeys::campaign_entries(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn invalid_offsets_and_truncated_tables_return_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Test.SC2Map");
        let mut data = fixture(KEYS);
        data.pop();
        std::fs::write(&path, &data).unwrap();
        assert!(Archive::open(&path).unwrap().read(KEYS).is_err());
        data[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        std::fs::write(&path, &data).unwrap();
        assert!(Archive::open(&path).is_err());
        std::fs::write(&path, b"MPQ\x1a").unwrap();
        assert!(campaign_units(dir.path()).is_err());
    }

    #[test]
    fn raw_sector_and_unsupported_codec_are_distinguished() {
        let mut out = vec![];
        decode(&[2, 3, 4], 3, &mut out).unwrap();
        assert_eq!(out, vec![2, 3, 4]);
        assert!(decode(&[0xff, 0], 32, &mut out).is_err());
    }
}
