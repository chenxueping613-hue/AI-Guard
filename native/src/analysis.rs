use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub fn radar(v:&Value)->Option<Value>{
    let stamp=v[1].as_f64()?;
    let rows=v[2].as_array()?;
    let scale=v[3].as_f64()?*1e6;
    if scale<=0.0 {return None}
    let mut files=&v[5];
    if !files.is_null() && !(0.0..=35.0).contains(&(stamp-files["stamp"].as_f64()?)){
        files=&Value::Null;
    }
    let mut writes=Vec::new();
    for row in rows {
        let bytes=row[3].as_u64()?;
        if bytes>0 {writes.push((bytes,row[1].as_str()?,row[0][0].as_u64()?));}
    }
    writes.sort_unstable_by(|a,b|b.cmp(a));
    let total=writes.iter().map(|r|r.0 as f64).sum::<f64>();
    let mut items:Vec<_>=writes.iter().take(2).map(|(bytes,name,pid)|
        json!(["write",name,pid,*bytes as f64/scale])).collect();
    let mut peers:Vec<Value>=Vec::new();
    if let Some(list)=v[4].as_array(){
        for peer in list {
            let ip=peer[2].as_str()?;
            let port=peer[3].as_u64()?;
            let address=if ip.contains(':'){format!("[{ip}]:{port}")}else{format!("{ip}:{port}")};
            let item=json!(["tcp",peer[0],peer[1],address]);
            if peers.len()<2 {peers.push(item)}
            else if peers[0][2]==peers[1][2] && peers[0][2]!=item[2]{peers[1]=item;}
        }
    }
    items.extend(peers);
    Some(json!({"stamp":v[1],"processes":rows.len(),"files":files,"write":total/scale,
                "tcp":v[4].as_array().map(Vec::len),"items":items}))
}

pub fn stats(v:&Value)->Option<Value>{
    let mut data=BTreeMap::new();
    let elapsed=v[2].as_f64()?;
    if elapsed<=0.0 {return None}
    for row in v[1].as_array()? {
        let group=data.entry(row[1].as_str()?).or_insert([0.0;5]);
        group[0]+=1.0;
        group[1]+=row[2].as_f64()?/elapsed/1e6;
        group[2]+=row[3].as_f64()?/elapsed/1e6;
    }
    for col in 3..=4 {
        for name in v[col].as_array()? {
            data.entry(name.as_str()?).or_insert([0.0;5])[col]+=1.0;
        }
    }
    let mut out=serde_json::Map::new();
    for (name,r) in data {
        out.insert(name.into(),json!([r[0] as u64,r[1],r[2],r[3] as u64,r[4] as u64]));
    }
    Some(Value::Object(out))
}

pub fn family(v:&Value)->Option<Value>{
    let mut entries=HashMap::new();
    for row in v[1].as_array()? {entries.insert(row[0].as_u64()?,row);}
    let mut roots=HashMap::new();
    for row in v[2].as_array()? {roots.insert(row[0].as_u64()?,row);}
    let own=v[3].as_u64()?;
    let mut found=Vec::new();
    for row in v[1].as_array()? {
        let mut pid=row[0].as_u64()?;
        let mut visited=HashSet::new();
        while let Some(node)=entries.get(&pid) {
            if pid==own || !visited.insert(pid){break}
            let born=node[2].as_f64()?;
            if let Some(root)=roots.get(&pid) {
                if root[1].as_f64()?==born {
                    found.push(json!([row[0],root[2],row[3],row[1],row[2],visited.len()-1]));
                    break
                }
            }
            pid=node[1].as_u64()?;
            if let Some(parent)=entries.get(&pid){
                if parent[2].as_f64()?>born {break}
            }
        }
    }
    Some(json!(found))
}

pub fn suggestions(v:&Value)->Option<Value>{
    let now=v[1].as_f64()?;
    let mut rows=Vec::new();
    let mut total=0u64;
    for row in v[2].as_array()? {
        let days=((now-row[3].as_f64()?/1e9)/86400.0) as u64;
        let status=if row[4].as_bool()? {"运行中，跳过"}
            else if row[1]=="项目构建" {"项目目录，手动核对"}
            else if days<30 {"近期有变动，保留"}
            else {total+=row[2].as_u64()?;"建议复核"};
        rows.push(json!([row[0],status,row[1],row[5],days,row[0]]));
    }
    rows.sort_by(|a,b|(a[1]!="建议复核").cmp(&(b[1]!="建议复核"))
        .then_with(||b[3].as_f64().partial_cmp(&a[3].as_f64()).unwrap_or(std::cmp::Ordering::Equal)));
    Some(json!([rows,total]))
}

#[test]
fn nearest_parent_and_reused_pid(){
    let entries=json!([[1,0,10,"a"],[2,1,20,"b"],[3,2,30,"c"],[4,1,5,"d"],[5,5,1,"e"]]);
    let roots=json!([[1,10,"A"],[2,20,"B"]]);
    let result=family(&json!(["family",entries,roots,99])).unwrap();
    assert_eq!(result[2],json!([3,"B","c",2,30,1]));
    assert_eq!(result.as_array().unwrap().len(),3);
}
