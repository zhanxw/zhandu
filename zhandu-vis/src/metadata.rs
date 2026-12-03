//! Timestamp scheduling is independent of import/indexing. Updates replace only
//! queued work; completed lookups survive changes to the displayed preview.
use crate::{State, data, latest::Latest};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
pub type Key = (PathBuf, (i64, i64));
#[derive(Clone)]
pub struct File {
    pub id: i64,
    pub key: Key,
}
#[derive(Clone)]
pub struct Plan {
    pub root: PathBuf,
    pub files: Vec<File>,
}
pub struct Update {
    pub id: u64,
    pub version: u64,
    pub plan: Plan,
    pub refresh: bool,
}

pub fn start(state: Arc<Mutex<State>>) -> Arc<Latest<Update>> {
    let queue = Arc::new(Latest::<Update>::new());
    let receiver = Arc::clone(&queue);
    thread::Builder::new().name("zhandu-vis-metadata".into()).spawn(move || {
        let pool=rayon::ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        let (done,results)=mpsc::channel::<(Key,Option<Option<u64>>)>();
        let mut active:Option<Update>=None;
        let mut cache=HashMap::<Key,(u64,Instant)>::new();
        let mut completed=HashMap::<Key,Option<u64>>::new();
        let mut in_flight=HashSet::<Key>::new();
        let mut last=Instant::now();let mut dirty=false;
        loop {
            if let Some(update)=receiver.try_recv() {
                if active.as_ref().is_none_or(|a|a.id!=update.id)||update.refresh {completed.clear();}
                cache.retain(|_,(_,t)|t.elapsed()<Duration::from_secs(60));
                if update.refresh {for f in &update.plan.files {cache.remove(&f.key);}}
                active=Some(update);dirty=true;last=Instant::now()-Duration::from_secs(1);
            }
            while let Ok((key,result))=results.try_recv() {
                in_flight.remove(&key);
                if let Some(time)=result {
                    if let Some(time)=time {
                        if cache.len()>=2048 && let Some(key)=cache.iter().min_by_key(|(_,v)|v.1).map(|(k,_)|k.clone()) {cache.remove(&key);}
                        cache.insert(key.clone(),(time,Instant::now()));
                    }
                    completed.insert(key,time);dirty=true;
                }
            }
            let Some(a)=active.as_ref() else {thread::sleep(Duration::from_millis(20));continue;};
            let (valid,priority)={let s=state.lock().unwrap();(s.id==a.id&&s.display_version==a.version&&s.timestamps_enabled,s.priority)};
            if !valid {thread::sleep(Duration::from_millis(20));continue;}
            // Keep only current entries plus two active calls; never grow with preview history.
            completed.retain(|key,_|a.plan.files.iter().any(|f|&f.key==key)||in_flight.contains(key));
            for file in &a.plan.files {
                if let Some((time,_))=cache.get(&file.key) {completed.entry(file.key.clone()).or_insert(Some(*time));}
            }
            let mut pending:Vec<_>=a.plan.files.iter().enumerate().filter(|(_,f)|!completed.contains_key(&f.key)&&!in_flight.contains(&f.key)).collect();
            pending.sort_by_key(|(i,f)|(Some(f.id)!=priority,*i));
            for (_index,file) in pending.into_iter().take(2usize.saturating_sub(in_flight.len())) {
                let key=file.key.clone();in_flight.insert(key.clone());
                let root=a.plan.root.clone();let id=a.id;let shared=Arc::clone(&state);let done=done.clone();
                pool.spawn(move || {
                    let allowed={let s=shared.lock().unwrap();s.id==id&&s.timestamps_enabled};
                    if !allowed {let _=done.send((key,None));return;}
                    #[cfg(debug_assertions)] {
                        let delay_key=if _index==0&&std::env::var_os("ZHANDU_VIS_TEST_METADATA_FIRST_DELAY_MS").is_some(){"ZHANDU_VIS_TEST_METADATA_FIRST_DELAY_MS"}else{"ZHANDU_VIS_TEST_METADATA_DELAY_MS"};
                        if let Ok(delay)=std::env::var(delay_key)&&let Ok(ms)=delay.parse::<u64>() {thread::sleep(Duration::from_millis(ms.min(5000)));}
                    }
                    let time=data::live_mtime(&root,&key.0,key.1);
                    let _=done.send((key,Some(time)));
                });
                dirty=true;
            }
            let all_done=a.plan.files.iter().all(|f|completed.contains_key(&f.key));
            if dirty&&(last.elapsed()>=Duration::from_millis(250)||all_done) {
                let mut s=state.lock().unwrap();
                if s.id==a.id&&s.display_version==a.version&&s.timestamps_enabled
                    && let Some(value)=s.preview.as_mut() {
                        let mut ready=0;let mut unavailable=0;let mut reading=0;
                        for (entry,file) in value["files"].as_array_mut().unwrap().iter_mut().zip(&a.plan.files) {
                            if let Some(time)=completed.get(&file.key) {
                                entry["modified"]=json!(time);
                                entry["metadata_state"]=json!(if time.is_some(){ready+=1;"ready"}else{unavailable+=1;"unavailable"});
                            } else {entry["metadata_state"]=json!("pending");if in_flight.contains(&file.key){reading+=1;}}
                        }
                        let queued=a.plan.files.len()-ready-unavailable-reading;
                        let finished=value["preview"]!=true&&all_done;
                        let result=if finished {Some(json!({"data":value.clone()}))}else{None};
                        s.metadata_progress=format!("Timestamps: {ready} ready · {queued} queued · {reading} reading · {unavailable} unavailable");
                        s.revision+=1;
                        if finished {s.result=result;}
                }
                dirty=false;last=Instant::now();
            }
            thread::sleep(Duration::from_millis(20));
        }
    }).expect("timestamp scheduler");
    queue
}
