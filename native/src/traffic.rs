//! Windows TCP ESTATS_DATA_ROD_v0. Unavailable counters remain unknown.
use std::net::Ipv4Addr;
use serde_json::Value;
#[link(name="iphlpapi")]
extern "system" {
    fn GetPerTcpConnectionEStats(row:*const u32,kind:u32,rw:*mut u8,rw_version:u32,rw_size:u32,
        ros:*mut u8,ros_version:u32,ros_size:u32,rod:*mut u64,rod_version:u32,rod_size:u32)->u32;
    fn SetPerTcpConnectionEStats(row:*const u32,kind:u32,rw:*const u8,version:u32,size:u32,
        offset:u32,flags:u32)->u32;
}

#[link(name="iphlpapi")]
extern "system" {
 fn GetPerTcp6ConnectionEStats(row:*const u32,kind:u32,rw:*mut u8,rw_version:u32,rw_size:u32,
        ros:*mut u8,ros_version:u32,ros_size:u32,rod:*mut u64,rod_version:u32,rod_size:u32)->u32;
 fn SetPerTcp6ConnectionEStats(row:*const u32,kind:u32,rw:*const u8,version:u32,size:u32,offset:u32,flags:u32)->u32;
}
fn read(row:&[u32],enable:bool)->Result<(u64,u64),u32>{
    let get=if row.len()==13{GetPerTcp6ConnectionEStats}else{GetPerTcpConnectionEStats};
    let set=if row.len()==13{SetPerTcp6ConnectionEStats}else{SetPerTcpConnectionEStats};
    let mut data=[0u64;12];
    for attempt in 0..2{
        // Windows probes the one-byte BOOLEAN through aligned writable storage.
        let mut enabled=0u32;
        let status=unsafe{get(row.as_ptr(),1,(&mut enabled as *mut u32).cast(),0,1,
            std::ptr::null_mut(),0,0,std::ptr::null_mut(),0,0)};
        if status!=0{return Err(status)}
        if enabled!=0{
            let code=unsafe{get(row.as_ptr(),1,std::ptr::null_mut(),0,0,
                std::ptr::null_mut(),0,0,data.as_mut_ptr(),0,96)};
            return if code==0 {Ok((data[0],data[2]))}else{Err(code)}
        }
        if !enable || attempt==1{return Err(0)}
        enabled=1;let result=unsafe{set(row.as_ptr(),1,(&mut enabled as *mut u32).cast(),0,1,0,0)};
        if result!=0{return Err(result)}
    }
    Err(0)
}
pub fn query(v:&Value)->Result<(u64,u64),u32>{
    let addr=|i:usize|Some(u32::from_ne_bytes(v[i][0].as_str()?.parse::<Ipv4Addr>().ok()?.octets()));
    let port=|i:usize|Some(u16::try_from(v[i][1].as_u64()?).ok()?.to_be() as u32);
    if v[1][0].as_str().is_some_and(|s|s.contains(':') ){
        let mut row=[0u32;13];
        for (i,offset) in [(1usize,1usize),(2,7)]{
            let bytes=v[i][0].as_str().ok_or(87u32)?.parse::<std::net::Ipv6Addr>().map_err(|_|87u32)?.octets();
            if bytes[0]==0xfe && bytes[1]&0xc0==0x80{return Err(50)}
            for j in 0..4{row[offset+j]=u32::from_ne_bytes(bytes[j*4..j*4+4].try_into().unwrap());}
            row[offset+5]=port(i).ok_or(87u32)?;
        }
        row[0]=5;
        return read(&row,v[3]==true);
    }
    read(&[5,addr(1).ok_or(87u32)?,port(1).ok_or(87u32)?,addr(2).ok_or(87u32)?,port(2).ok_or(87u32)?],v[3]==true)
}
pub fn counters(v:&Value)->Option<(u64,u64)>{query(v).ok()}
#[test]
fn no_ipv6_fabrication(){
    assert_eq!(counters(&serde_json::json!(["traffic",["::1",80],["::1",90],false])),None);
}
