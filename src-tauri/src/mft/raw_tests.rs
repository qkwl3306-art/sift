use super::*;
use std::io::Cursor;
const R:usize=1024;
const C:usize=4096;
const FRN5:u64=(5<<48)|5;
fn put16(b:&mut [u8],i:usize,v:u16){b[i..i+2].copy_from_slice(&v.to_le_bytes())}
fn put32(b:&mut [u8],i:usize,v:u32){b[i..i+4].copy_from_slice(&v.to_le_bytes())}
fn put64(b:&mut [u8],i:usize,v:u64){b[i..i+8].copy_from_slice(&v.to_le_bytes())}
fn res(ty:u32,val:&[u8])->Vec<u8>{
    let mut a=vec![0;(24+val.len()).next_multiple_of(8)];
    let ln=a.len() as u32;
    put32(&mut a,0,ty); put32(&mut a,4,ln); put32(&mut a,16,val.len() as u32); put16(&mut a,20,24);
    a[24..24+val.len()].copy_from_slice(val);
    a
}
fn non(ty:u32,start:u64,last:u64,sz:u64,instance:u16,run:&[u8])->Vec<u8>{
    let mut a=vec![0;(64+run.len()).next_multiple_of(8)];
    let ln=a.len()as u32;
    put32(&mut a,0,ty);put32(&mut a,4,ln);a[8]=1;
    put16(&mut a,14,instance);put64(&mut a,16,start);put64(&mut a,24,last);put16(&mut a,32,64);
    put64(&mut a,40,sz);put64(&mut a,48,sz);put64(&mut a,56,sz);
    a[64..64+run.len()].copy_from_slice(run);
    a
}
fn fname(parent:u64,n:&str,ns:u8,at:u32)->Vec<u8>{
    let wide:Vec<u8>=n.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut a=vec![0;66+wide.len()];
    put64(&mut a,0,parent);put32(&mut a,56,at);a[64]=(wide.len()/2)as u8;a[65]=ns;
    a[66..].copy_from_slice(&wide);
    res(NAME,&a)
}
fn mft_record(id:u32,seq:u16,flags:u16,base:u64,values:&[Vec<u8>])->[u8;R]{
    let mut b=[0;R];
    b[..4].copy_from_slice(b"FILE");put16(&mut b,4,48);put16(&mut b,6,3);
    put16(&mut b,16,seq);put16(&mut b,20,56);put16(&mut b,22,flags);put64(&mut b,32,base);put32(&mut b,44,id);
    let mut off=56;
    for value in values {
        b[off..off+value.len()].copy_from_slice(value);off+=value.len();
    }
    put32(&mut b,off,u32::MAX);
    put32(&mut b,24,(off+8)as u32);put32(&mut b,28,R as u32);
    put16(&mut b,48,0xa6cb);
    for i in 1..=2 {
        let footer=u16at(&b,i*512-2).unwrap();
        put16(&mut b,48+i*2,footer);put16(&mut b,i*512-2,0xa6cb);
    }
    b
}
fn list_item(ty:u32,vcn:u64,frn:u64,instance:u16)->Vec<u8>{
    let mut b=vec![0;32];put32(&mut b,0,ty);put16(&mut b,4,32);put64(&mut b,8,vcn);put64(&mut b,16,frn);put16(&mut b,24,instance);b
}
fn make_image(bitmap_nonresident:bool)->Vec<u8>{
    let mut img=vec![0;32*C];
    img[3..11].copy_from_slice(b"NTFS    ");put16(&mut img,11,512);img[13]=8;
    put64(&mut img,40,256);put64(&mut img,48,4);img[64]=246;img[510..512].copy_from_slice(&[0x55,0xaa]);
    let data=non(DATA,0,1,24*R as u64,1,&[0x11,2,4,0]);
    let bitmap=[0x61,0,0b11011111]; // slots 16..23: all except slot 21
    let ba=if bitmap_nonresident {
        img[20*C..20*C+3].copy_from_slice(&bitmap);
        non(BITMAP,0,0,3,2,&[0x11,1,20,0])
    }else{res(BITMAP,&bitmap)};
    let al=res(LIST,&list_item(DATA,2,(7<<48)|6,4));
    [&mft_record(0,1,1,0,&[data,ba,al])].into_iter()
        .for_each(|b|img[4*C..4*C+R].copy_from_slice(b));
    img[4*C+5*R..4*C+6*R].copy_from_slice(&mft_record(5,5,3,0,&[]));
    img[4*C+6*R..4*C+7*R].copy_from_slice(&mft_record(6,7,1,1<<48,
        &[non(DATA,2,5,0,4,&[0x11,2,15,0x11,2,252,0])]));
    let mut add=|idx:usize,b:[u8;R]|{let offset=11*C+(idx-16)*R;img[offset..offset+R].copy_from_slice(&b);};
    add(16,mft_record(16,9,1,0,&[
        fname(FRN5,"song.wav",1,0),fname(FRN5,"SONG~1.WAV",2,0),res(DATA,b"secret")
    ]));
    add(17,mft_record(17,8,1,0,&[
        fname(FRN5,"large.bin",1,0),non(DATA,0,0,9000,2,&[0x11,1,30,0])
    ]));
    add(18,mft_record(18,2,1,0,&[fname(FRN5,"bad/name",1,0),res(DATA,b"bad")]));
    let mut corrupt=mft_record(19,3,1,0,&[fname(FRN5,"torn",1,0)]);corrupt[511]^=1;add(19,corrupt);
    add(20,mft_record(20,4,1,0,&[fname(FRN5,"other-link",1,0),fname(FRN5,"link2",3,0)]));
    add(21,mft_record(21,6,1,0,&[fname(FRN5,"deleted-by-bitmap",1,0),res(DATA,b"data")]));
    add(22,mft_record(22,5,0,0,&[fname(FRN5,"inactive",1,0)]));
    add(23,mft_record(23,6,3,0,&[fname(FRN5,"junction",1,REPARSE)]));
    img
}
#[test]
fn raw_image_fragmented_mapping_bitmap_usa_and_utf16_names() {
    for nonresident in [false,true] {
        let cancel=AtomicBool::new(false);
        let mut m=Mft::open(Cursor::new(make_image(nonresident)),FRN5,&cancel).unwrap();
        let mut scratch=vec![0;8*R];
        let mut got=Vec::new();
        let mut visit=|r|{got.push(r);Ok(())};
        assert_eq!(m.next(&mut scratch,&cancel,&mut visit),Ok(Some(2)));
        assert_eq!(m.next(&mut scratch,&cancel,&mut visit),Ok(None));
        assert_eq!(got.len(),4);
        assert_eq!(got[0].id,(9<<48)|16);
        assert_eq!(got[0].names.len(),1);
        assert_eq!(got[0].names[0].component,"song.wav");
        assert_eq!(got[0].eof,Some(6));
        assert_eq!(got[1].eof,Some(9000));
        assert_eq!(got[2].names.len(),2);
        assert_eq!(got[3].attrs,DIR|REPARSE);
    }
}
#[test]
fn boot_corruption_mismatched_root_sparse_and_corrupt_maps_are_rejected() {
    let cancel=AtomicBool::new(false);
    assert!(Mft::open(Cursor::new(make_image(false)),FRN5+(1<<48),&cancel).is_err());
    for (pos, val) in [(3,0),(11,3),(64,0),(4*C+511,0),(4*C+56+64,0x01),
        (4*C+6*R+56+66,40)] {
        let mut img=make_image(false);
        img[pos]=val;
        assert!(Mft::open(Cursor::new(img),FRN5,&cancel).is_err(),"offset {pos}");
    }
}
#[test]
fn raw_reader_does_not_follow_ordinary_file_run_or_ignore_cancel() {
    struct Guard(Cursor<Vec<u8>>);
    impl Seek for Guard { fn seek(&mut self, s:SeekFrom)->std::io::Result<u64>{self.0.seek(s)} }
    impl Read for Guard {
        fn read(&mut self,b:&mut[u8])->std::io::Result<usize>{
            let start=self.0.position();
            assert!(start+b.len() as u64<=30*C as u64); // user's sole nonresident file lives at cluster 30
            assert_eq!(start%512,0);
            assert_eq!(b.as_ptr().align_offset(ALIGNMENT),0);
            self.0.read(b)
        }
    }
    let cancel=AtomicBool::new(false);
    let mut m=Mft::open(Guard(Cursor::new(make_image(true))),FRN5,&cancel).unwrap();
    let mut scratch=vec![0;8*R];
    let mut visited=0;
    let result=m.next(&mut scratch,&cancel,&mut |_|{
        visited+=1;cancel.store(true,std::sync::atomic::Ordering::Relaxed);Ok(())
    });
    assert_eq!(visited,1);assert_eq!(result,Err(Stop::Cancelled));
}


#[test]
fn raw_large_batch_preserves_slot_order_in_parallel() {
    let cancel = AtomicBool::new(false);
    const END:usize = 1040;
    let mut img = make_image(false);
    img.resize(320*C,0);
    put64(&mut img,40,(320*C/512) as u64);
    let mut bitmap=vec![255;END/8];
    bitmap[17/8] &= !(1 << (17%8));
    let mft_data=non(DATA,0,259,(END*R) as u64,1,&[0x12,4,1,4,0]);
    img[4*C..4*C+R].copy_from_slice(&mft_record(0,1,1,0,&[mft_data,res(BITMAP,&bitmap)]));
    for i in 16..END {
        let f=mft_record(i as u32, 23, 1, 0, &[fname(FRN5,"test",1,0),res(DATA,&[4])]);
        let start=4*C+i*R;
        img[start..start+R].copy_from_slice(&f);
    }
    let mut m=Mft::open(Cursor::new(img),FRN5,&cancel).unwrap();
    let mut got=Vec::new();
    let mut buf=vec![0;END*R];
    assert_eq!(m.next(&mut buf,&cancel,&mut |r|{got.push(r.id & MASK); Ok(())}),Ok(Some(0)));
    assert_eq!(got,(16..END as u64).filter(|&n|n!=17).collect::<Vec<_>>());
}


#[test]
fn raw_ntfs_extended_attributes_do_not_mean_cloud_recall() {
    let mut si = [0u8; 72];
    put32(&mut si, 32, 0x0004_0020);
    let b = mft_record(16, 9, 1, 0, &[
        res(STD, &si), fname(FRN5, "regular-game.bin", 1, 0x0004_0020), res(DATA, b"data"),
    ]);
    let n = record(&b, 16).unwrap().unwrap();
    assert_eq!(n.attrs, 0x20);
    assert_eq!(n.id, (9<<48)|16);
    assert_eq!(n.eof, Some(4));
    put32(&mut si, 32, 0x0044_1024);
    let b = mft_record(16, 9, 1, 0, &[
        res(STD, &si), fname(FRN5, "protected.bin", 1, 0), res(REPARSE_ATTR, &[0; 8]),
    ]);
    assert_eq!(record(&b, 16).unwrap().unwrap().attrs, 0x0040_1424);
}

