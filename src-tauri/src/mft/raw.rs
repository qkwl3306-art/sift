//! Bounded raw reader of boot and $MFT (including its metadata attributes).
//! Never follows a user file's data runs or copies its resident data payload.
use super::{check, layout::{component, Name, Record}, ResultMft, Stop};
use std::{io::{Read, Seek, SeekFrom}, sync::{atomic::AtomicBool, OnceLock}};
use rayon::{prelude::*, ThreadPool, ThreadPoolBuilder};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY as DIR, FILE_ATTRIBUTE_REPARSE_POINT as REPARSE,
};

const MASK: u64 = (1 << 48) - 1;
const STD: u32 = 0x10;
const LIST: u32 = 0x20;
const NAME: u32 = 0x30;
const DATA: u32 = 0x80;
const REPARSE_ATTR: u32 = 0xc0;
const BITMAP: u32 = 0xb0;
const MAX_RECORDS: u64 = 16_000_000;
const MAX_LIST_BYTES: usize = 2 * 1024 * 1024;
const ALIGNMENT: usize = 4096;

fn fail(message: &str) -> Stop { Stop::Reason(message.into()) }
fn io_error(op: &str, e: std::io::Error) -> Stop {
    fail(&format!("{op}失败 (Win32 {})", e.raw_os_error().unwrap_or(0)))
}
fn u16at(b: &[u8], i: usize) -> ResultMft<u16> {
    Ok(u16::from_le_bytes(b.get(i..i+2).ok_or(Stop::Fallback)?.try_into().unwrap()))
}
fn u32at(b: &[u8], i: usize) -> ResultMft<u32> {
    Ok(u32::from_le_bytes(b.get(i..i+4).ok_or(Stop::Fallback)?.try_into().unwrap()))
}
fn u64at(b: &[u8], i: usize) -> ResultMft<u64> {
    Ok(u64::from_le_bytes(b.get(i..i+8).ok_or(Stop::Fallback)?.try_into().unwrap()))
}
fn part(b: &[u8], off: usize, len: usize) -> ResultMft<&[u8]> {
    b.get(off..off.checked_add(len).ok_or(Stop::Fallback)?).ok_or(Stop::Fallback)
}

#[derive(Clone, Copy)]
struct Geo { sector: usize, cluster: u64, bytes: u64, initial: u64, record: usize }
impl Geo {
    fn boot(b: &[u8]) -> ResultMft<Self> {
        if part(b,3,8)? != b"NTFS    " || part(b,510,2)? != [0x55,0xaa] {
            return Err(fail("NTFS 启动扇区签名无效"));
        }
        let sector = u16at(b,11)? as usize;
        if !matches!(sector, 512|1024|2048|4096) { return Err(fail("NTFS 扇区大小不受支持")) }
        let spc = b[13];
        let cluster = if spc >= 0xf4 { (sector as u64) << (256 - u32::from(spc)) }
            else { (sector as u64).checked_mul(u64::from(spc)).ok_or(Stop::Fallback)? };
        if !cluster.is_power_of_two() || cluster < sector as u64 || cluster > 2*1024*1024 {
            return Err(fail("NTFS 簇大小不受支持"));
        }
        let rec = b[64] as i8;
        let record = if rec < 0 { 1u64.checked_shl(u32::from(rec.unsigned_abs())).ok_or(Stop::Fallback)? }
            else { cluster.checked_mul(rec as u64).ok_or(Stop::Fallback)? };
        if !(512..=65536).contains(&record) || !record.is_power_of_two() {
            return Err(fail("NTFS FILE 记录大小不受支持"));
        }
        let bytes = u64at(b,40)?.checked_mul(sector as u64).filter(|&n| n >= cluster && n <= i64::MAX as u64).ok_or(Stop::Fallback)?;
        let initial = u64at(b,48)?.checked_mul(cluster).filter(|&p| p >= cluster && p <= bytes.saturating_sub(record)).ok_or(Stop::Fallback)?;
        Ok(Self { sector, cluster, bytes, initial, record: record as usize })
    }
}

#[repr(C, align(4096))]
#[derive(Clone, Copy)]
struct Aligned([u8; ALIGNMENT]);
struct Disk<R> { io: R, scratch: Vec<Aligned> }
impl<R: Read+Seek> Disk<R> {
    fn get(&mut self, off: u64, out: &mut [u8], sector: usize, limit: u64) -> ResultMft<()> {
        if out.is_empty() { return Ok(()) }
        let lower = off / sector as u64 * sector as u64;
        let start = (off-lower) as usize;
        let requested = start.checked_add(out.len()).ok_or(Stop::Fallback)?;
        let aligned = requested.div_ceil(sector) * sector;
        if aligned > 9*1024*1024 || lower.checked_add(aligned as u64).is_none_or(|end|end > limit) {
            return Err(fail("NTFS 元数据读取超出卷边界"));
        }
        self.scratch.resize(aligned.div_ceil(ALIGNMENT), Aligned([0;ALIGNMENT]));
        // SAFETY: initialized bytes within one aligned allocation, uniquely borrowed.
        let scratch = unsafe { std::slice::from_raw_parts_mut(self.scratch.as_mut_ptr().cast::<u8>(), aligned) };
        self.io.seek(SeekFrom::Start(lower)).map_err(|e| io_error("定位 NTFS 卷",e))?;
        let n = self.io.read(scratch).map_err(|e| io_error("读取 NTFS 元数据",e))?;
        if n != aligned { return Err(fail("NTFS 元数据读取长度不足")) }
        out.copy_from_slice(&scratch[start..requested]);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
struct Run { start: u64, end: u64, pos: u64 } // all byte units; non-sparse metadata only
fn runs(a: &[u8], geo: Geo, dest: &mut Vec<Run>) -> ResultMft<()> {
    if a.len()<64 || a[8]!=1 || u16at(a,12)? != 0 {
        return Err(fail("NTFS 元数据流带有压缩、稀疏或加密标记"));
    }
    let mut vcn = u64at(a,16)?;
    let last = u64at(a,24)?;
    let mut off = u16at(a,32)? as usize;
    if off < 64 || last < vcn { return Err(Stop::Fallback) }
    let mut lcn = 0i64;
    loop {
        let h=*a.get(off).ok_or(Stop::Fallback)?;
        off += 1;
        if h==0 { break }
        let n=(h&15) as usize;
        let d=(h>>4) as usize;
        if !(1..=8).contains(&n) || !(1..=8).contains(&d) || dest.len()>=131072 {
            return Err(fail("NTFS 元数据流包含非法或稀疏数据运行"));
        }
        let mut le=[0u8;8];
        le[..n].copy_from_slice(part(a,off,n)?);
        let count=u64::from_le_bytes(le);
        let delta=part(a,off+n,d)?;
        let mut signed=[if delta[d-1] & 128 != 0 {255} else {0};8];
        signed[..d].copy_from_slice(delta);
        lcn=lcn.checked_add(i64::from_le_bytes(signed)).filter(|&x|x>=0).ok_or(Stop::Fallback)?;
        off+=n+d;
        let next=vcn.checked_add(count).filter(|&v|v>vcn && v-1<=last).ok_or(Stop::Fallback)?;
        let pos=(lcn as u64).checked_mul(geo.cluster).ok_or(Stop::Fallback)?;
        let start=vcn.checked_mul(geo.cluster).ok_or(Stop::Fallback)?;
        let end=next.checked_mul(geo.cluster).ok_or(Stop::Fallback)?;
        if pos < geo.cluster || pos.checked_add(end-start).is_none_or(|v|v>geo.bytes) {
            return Err(fail("NTFS 元数据运行越界"));
        }
        dest.push(Run{start,end,pos});
        vcn=next;
    }
    if vcn.checked_sub(1)!=Some(last) { return Err(Stop::Fallback) }
    Ok(())
}
fn order(map: &mut [Run]) -> ResultMft<u64> {
    map.sort_unstable_by_key(|r|r.start);
    let mut end=0;
    for r in map {
        if r.start!=end { return Err(fail("NTFS 元数据映射不连续或重叠")) }
        end=r.end;
    }
    Ok(end)
}
fn read_map<R: Read+Seek>(disk:&mut Disk<R>, geo:Geo, map:&[Run], mut off:u64, mut out:&mut[u8])->ResultMft<()> {
    let mut i=map.partition_point(|r|r.end<=off);
    while !out.is_empty() {
        let r=map.get(i).filter(|r|r.start<=off && off<r.end).ok_or_else(||fail("NTFS 元数据映射缺少所需范围"))?;
        let n=(r.end-off).min(out.len() as u64) as usize;
        disk.get(r.pos+(off-r.start),&mut out[..n],geo.sector,geo.bytes)?;
        off += n as u64;
        out=&mut out[n..];
        i+=1;
    }
    Ok(())
}

fn fix(b: &mut [u8], sector: usize) -> ResultMft<()> {
    if part(b,0,4)?!=b"FILE" { return Err(Stop::Fallback) }
    let off=u16at(b,4)? as usize;
    let count=u16at(b,6)? as usize;
    // NTFS multi-sector transfer metadata normally uses 512-byte protection
    // units even on larger logical-sector volumes; accept validated geometry.
    let stride = if count == b.len()/512+1 { 512 } else { sector };
    if count<2 || b.len()%stride!=0 || count!=b.len()/stride+1
        || off < 42 || off%2!=0 || off.checked_add(count*2).is_none_or(|v|v>stride-2)
        || (u16at(b,20)? as usize) < off+count*2
    { return Err(Stop::Fallback) }
    let usn=u16at(b,off)?;
    for i in 1..count {
        let last=i*stride-2;
        if u16at(b,last)?!=usn { return Err(Stop::Fallback) }
        let restored=u16at(b,off+i*2)?.to_le_bytes();
        b[last..last+2].copy_from_slice(&restored);
    }
    Ok(())
}

fn attrs(b:&[u8], mut visit:impl FnMut(u32,&[u8])->ResultMft<()>) -> ResultMft<()> {
    let mut i=u16at(b,20)? as usize;
    let end=u32at(b,24)? as usize;
    if i<42 || i%8!=0 || end>b.len() || i>=end { return Err(Stop::Fallback) }
    let b=&b[..end];
    while i<end {
        let ty=u32at(b,i)?;
        if ty==u32::MAX { return Ok(()) }
        let n=u32at(b,i+4)? as usize;
        if n<24 || n%8!=0 { return Err(Stop::Fallback) }
        let a=part(b,i,n)?;
        if a[8]>1 { return Err(Stop::Fallback) }
        let name=a[9] as usize;
        if name>0 {
            let name_off=u16at(a,10)? as usize;
            if name_off<if a[8]==0 {24} else {64} { return Err(Stop::Fallback) }
            part(a,name_off,name*2)?;
        }
        visit(ty,a)?;
        i+=n;
    }
    Err(Stop::Fallback)
}
fn resident(a:&[u8])->ResultMft<&[u8]> {
    let off=u16at(a,20)? as usize;
    if a[8]!=0 || off<24 { return Err(Stop::Fallback) }
    part(a,off,u32at(a,16)? as usize)
}
fn value_len(a:&[u8])->ResultMft<u64> {
    if a[8]==0 { Ok(resident(a)?.len() as u64) }
    else { u64at(a,48).and_then(|n|if n<=i64::MAX as u64 {Ok(n)} else {Err(Stop::Fallback)}) }
}

#[derive(Clone, Copy)]
struct Extent { ty:u32, vcn:u64, frn:u64, instance:u16 }
fn list(b:&[u8], out:&mut Vec<Extent>)->ResultMft<()> {
    let mut i=0;
    while i<b.len() {
        if b[i..].iter().take(4).all(|&x|x==0) && b.len()-i<32 { break; }
        let ty=u32at(b,i)?;
        let len=u16at(b,i+4)? as usize;
        if len<26 || len%8!=0 || out.len()>=8192 { return Err(Stop::Fallback) }
        let item=part(b,i,len)?;
        if item[6]==0 && matches!(ty,DATA|BITMAP) {
            out.push(Extent{ty,vcn:u64at(item,8)?,frn:u64at(item,16)?,instance:u16at(item,24)?});
        }
        i+=len;
    }
    Ok(())
}

fn record(b:&[u8], slot:u64)->ResultMft<Option<Record>> {
    let flags=u16at(b,22)?;
    if flags&1==0 || u64at(b,32)?!=0 || slot<16 {return Ok(None)}
    let seq=u16at(b,16)? as u64;
    if seq==0 || (u16at(b,4)? >=48 && u32at(b,44)? as u64 != slot) {
        return Err(Stop::Fallback);
    }
    let mut result=Record{id:(seq<<48)|slot,attrs:if flags&2!=0{DIR}else{0},eof:None,names:Vec::new()};
    attrs(b,|ty,a|{
        match ty {
            // Raw STANDARD_INFORMATION bit 18 is NTFS EA, not an
            // enumeration-time RECALL_ON_OPEN flag. Verify the latter on live
            // Windows metadata, not on this on-disk bit.
            STD => result.attrs|=u32at(resident(a)?,32)? & !(DIR | 0x0004_0000),
            REPARSE_ATTR => result.attrs|=REPARSE,
            NAME => {
                let n=resident(a)?;
                let len=*n.get(64).ok_or(Stop::Fallback)? as usize;
                let ns=*n.get(65).ok_or(Stop::Fallback)?;
                if ns>3 {return Err(Stop::Fallback)}
                if ns!=2 {
                    let parent=u64at(n,0)?;
                    if parent==0 || result.names.len()>=1024 { return Err(Stop::Fallback) }
                    result.attrs|=u32at(n,56)?&REPARSE;
                    result.names.push(Name{parent,units:len,component:component(part(n,66,len*2)?)?});
                }
            }
            DATA if a[9]==0 && (a[8]==0 || u64at(a,16)?==0) => {
                if result.eof.replace(value_len(a)?).is_some() { return Err(Stop::Fallback) }
            }
            _ => (),
        }
        Ok(())
    })?;
    if result.names.is_empty() { return Err(Stop::Fallback) }
    Ok(Some(result))
}

pub(super) struct Mft<R> {
    disk:Disk<R>, geo:Geo, data:Vec<Run>, bitmap:Vec<u8>, slot:u64, limit:u64,
}
impl<R:Read+Seek> Mft<R> {
    pub(super) fn open(io:R, expected_root:u64, cancel:&AtomicBool)->ResultMft<Self> {
        let mut disk=Disk{io,scratch:Vec::new()};
        let mut boot=[0u8;ALIGNMENT];
        disk.get(0,&mut boot,ALIGNMENT,u64::MAX)?;
        let geo=Geo::boot(&boot).map_err(|e|if e==Stop::Fallback{fail("NTFS 启动扇区几何参数无效")}else{e})?;
        let mut base=vec![0;geo.record];
        disk.get(geo.initial,&mut base,geo.sector,geo.bytes)?;
        fix(&mut base,geo.sector).map_err(|_|fail("$MFT 主记录 USA 校验失败"))?;
        if u16at(&base,22)?&1==0 || u64at(&base,32)?!=0 || u16at(&base,16)?==0 {
            return Err(fail("$MFT 主记录头无效"));
        }
        let mut data=Vec::new();
        let mut bitmap_map=Vec::new();
        let mut bitmap=Vec::new();
        let mut list_values=Vec::new();
        let mut inline=Vec::new();
        let mut total=None;
        let mut used=None;
        let mut bitmap_len=None;
        let mut bitmap_initialized=None;
        attrs(&base,|ty,a|{
            if a[9]!=0 {return Ok(())}
            if matches!(ty,DATA|BITMAP) {
                let start=if a[8]==0 {0} else {u64at(a,16)?};
                if start==0 {
                    let len=value_len(a)?;
                    let initialized=if a[8]==0 {len} else {u64at(a,56)?};
                    let (l,i)=if ty==DATA {(&mut total,&mut used)} else {(&mut bitmap_len,&mut bitmap_initialized)};
                    if l.replace(len).is_some() || initialized>len { return Err(Stop::Fallback) }
                    *i=Some(initialized);
                }
                inline.push((ty,start,u16at(a,14)?));
                if ty==BITMAP && a[8]==0 {
                    bitmap.extend_from_slice(resident(a)?);
                } else {
                    runs(a,geo,if ty==DATA{&mut data}else{&mut bitmap_map})?;
                }
            } else if ty==LIST {
                if !list_values.is_empty() {return Err(fail("$MFT 包含多个 ATTRIBUTE_LIST"))}
                let n=usize::try_from(value_len(a)?).ok().filter(|&n|n<=MAX_LIST_BYTES).ok_or(Stop::Fallback)?;
                if a[8]==0 {list_values.extend_from_slice(resident(a)?);}
                else {
                    if u64at(a,16)?!=0 || u64at(a,56)?<n as u64 {return Err(Stop::Fallback)}
                    let mut m=Vec::new();
                    runs(a,geo,&mut m)?;
                    if order(&mut m)? < n as u64 {return Err(Stop::Fallback)}
                    list_values.resize(n,0);
                    read_map(&mut disk,geo,&m,0,&mut list_values)?;
                }
            }
            Ok(())
        }).map_err(|e|if e==Stop::Fallback{fail("$MFT 基础属性结构无效")}else{e})?;
        let total=total.ok_or_else(||fail("$MFT 缺少无名 DATA"))?;
        let used=used.unwrap_or(0);
        let limit=used/(geo.record as u64);
        if used%(geo.record as u64)!=0 || !(16..=MAX_RECORDS).contains(&limit) {
            return Err(fail("$MFT 逻辑记录数超出支持范围"));
        }
        let mut refs=Vec::new();
        list(&list_values,&mut refs).map_err(|_|fail("$MFT ATTRIBUTE_LIST 记录边界无效"))?;
        let base_id=(u16at(&base,16)? as u64)<<48;
        refs.retain(|e|e.frn!=base_id || !inline.contains(&(e.ty,e.vcn,e.instance)));
        refs.sort_unstable_by_key(|e|(e.ty!=DATA,e.vcn));
        let mut ext=vec![0;geo.record];
        let mut cached=u64::MAX;
        for r in refs {
            check(cancel)?;
            let id=r.frn&MASK;
            if id==0 || id>=limit || r.frn>>48==0 {return Err(fail("$MFT 扩展属性引用无效"))}
            // The next extent must be reachable through the contiguous prefix
            // already described by earlier extents. Never guess its LCN.
            if cached!=r.frn {
                order(&mut data)?;
                read_map(&mut disk,geo,&data,id*geo.record as u64,&mut ext)
                    .map_err(|_|fail("$MFT 扩展记录不在已验证的数据运行内"))?;
                fix(&mut ext,geo.sector).map_err(|_|fail("$MFT 扩展记录 USA 校验失败"))?;
                if u16at(&ext,22)?&1==0 || u64at(&ext,32)?!=base_id ||
                    u16at(&ext,16)? as u64!=r.frn>>48 ||
                    (u16at(&ext,4)? >= 48 && u32at(&ext,44)? as u64!=id) {
                    return Err(fail("$MFT 扩展记录身份不匹配"));
                }
                cached=r.frn;
            }
            let mut found=false;
            attrs(&ext,|ty,a|{
                if ty==r.ty && a[9]==0 && a[8]==1 && u16at(a,14)?==r.instance && u64at(a,16)?==r.vcn {
                    if found {return Err(Stop::Fallback)}
                    found=true;
                    runs(a,geo,if ty==DATA{&mut data}else{&mut bitmap_map})?;
                }
                Ok(())
            })?;
            if !found {return Err(fail("$MFT 扩展记录缺少引用的属性"))}
        }
        if order(&mut data)? < total || data.first().is_none_or(|r|r.pos!=geo.initial) {
            return Err(fail("$MFT DATA 映射不完整"));
        }
        let n=limit.div_ceil(8) as usize;
        if bitmap_initialized.is_none_or(|x|x<n as u64) {
            return Err(fail("$MFT 分配位图缺失或过短"));
        }
        if bitmap.is_empty() {
            if order(&mut bitmap_map)? < n as u64 {return Err(fail("$MFT 位图映射不完整"))}
            bitmap.resize(n,0);
            read_map(&mut disk,geo,&bitmap_map,0,&mut bitmap)?;
        }
        if bitmap.len()<n || bitmap[0]&0x21 !=0x21 {return Err(fail("$MFT 位图未标记系统根记录"))}
        read_map(&mut disk,geo,&data,5*geo.record as u64,&mut ext)?;
        fix(&mut ext,geo.sector)?;
        if u16at(&ext,22)?&3!=3 || u64at(&ext,32)?!=0 || ((u16at(&ext,16)? as u64)<<48)|5 != expected_root {
            return Err(fail("NTFS 根目录句柄与 $MFT 根记录不匹配"));
        }
        Ok(Self{disk,geo,data,bitmap,slot:16,limit})
    }

    pub(super) fn next(&mut self,out:&mut[u8],cancel:&AtomicBool,visit:&mut dyn FnMut(Record)->ResultMft<()>)->ResultMft<Option<u64>> {
        if self.slot>=self.limit {return Ok(None)}
        let rec=self.geo.record;
        let n=((out.len()/rec) as u64).min(self.limit-self.slot);
        if n==0 {return Err(Stop::Fallback)}
        let start=self.slot;
        self.slot+=n;
        let has=|id:u64| self.bitmap[(id/8) as usize]&(1u8<<(id%8))!=0;
        let Some(first)=(start..start+n).find(|&id|has(id)) else {return Ok(Some(0))};
        let last=(first..start+n).rev().find(|&id|has(id)).unwrap_or(first)+1;
        let out=&mut out[..(last-first) as usize*rec];
        read_map(&mut self.disk,self.geo,&self.data,first*rec as u64,out)?;
        let sector=self.geo.sector;
        let decode = |i:usize,b:&mut[u8]| {
            check(cancel)?;
            let slot=first+i as u64;
            if !has(slot) {return Ok((None,0))}
            match fix(b,sector).and_then(|_|record(b,slot)) {
                Ok(r) => Ok((r,0)),
                Err(_) => Ok((None,1)),
            }
        };
        let mut skipped=0;
        if out.len()/rec >= 1024 {
            // Bound worker count and queued results to one 8 MiB read.
            // Preserve slot order and keep the shared assembler on the caller.
            static POOL:OnceLock<Option<ThreadPool>>=OnceLock::new();
            let workers=POOL.get_or_init(|| {
                let n=std::thread::available_parallelism().map_or(1,|n|n.get()).min(8);
                (n>1).then(||ThreadPoolBuilder::new().num_threads(n).build().ok()).flatten()
            });
            if let Some(pool)=workers {
                let results=pool.install(|| out.par_chunks_exact_mut(rec).enumerate()
                    .map(|(i,b)|decode(i,b)).collect::<Vec<ResultMft<_>>>());
                for r in results {
                    check(cancel)?;
                    let (record,count)=r?;
                    if let Some(r)=record {visit(r)?}
                    skipped+=count;
                }
                return Ok(Some(skipped));
            }
        }
        for (i,b) in out.chunks_exact_mut(rec).enumerate() {
            let (record,count)=decode(i,b)?;
            if let Some(r)=record {visit(r)?}
            skipped+=count;
        }
        Ok(Some(skipped))
    }
}

#[cfg(test)]
#[path="raw_tests.rs"]
mod tests;

