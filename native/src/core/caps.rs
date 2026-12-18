//! Limits apply to this monitor only. Called after all child-launching subcommands.
use std::io;
#[link(name="kernel32")]
extern "system" {
 fn CreateJobObjectW(sa:usize,name:usize)->usize;
 fn SetInformationJobObject(job:usize,class:u32,data:*const u8,size:u32)->i32;
 fn QueryInformationJobObject(job:usize,class:u32,data:*mut u8,size:u32,used:usize)->i32;
 fn AssignProcessToJobObject(job:usize,proc:usize)->i32;
 fn IsProcessInJob(proc:usize,job:usize,inside:*mut i32)->i32;
 fn GetCurrentProcess()->usize;
 fn CloseHandle(job:*mut std::ffi::c_void)->i32;
}
#[repr(C)]
#[derive(Default)]
struct Limits{
 user_time:i64,job_time:i64,flags:u32,min:usize,max:usize,processes:u32,
 affinity:usize,priority:u32,scheduling:u32,io:[u64;6],commit:usize,
 job_commit:usize,peak:usize,job_peak:usize
}
struct Job(usize);
impl Drop for Job{fn drop(&mut self){unsafe{CloseHandle(self.0 as _);}}}
fn check(v:i32)->io::Result<()>{
 if v==0{Err(io::Error::last_os_error())}else{Ok(())}
}
fn configure<T:Default>(job:usize,class:u32,val:&T)->io::Result<T>{
 let mut read=T::default();
 unsafe{
  check(SetInformationJobObject(job,class,std::ptr::from_ref(val).cast(),size_of::<T>() as u32))?;
  check(QueryInformationJobObject(job,class,std::ptr::from_mut(&mut read).cast(),size_of::<T>() as u32,0))?;
 }
 Ok(read)
}
pub fn apply(cpu:u32,mib:usize)->io::Result<()>{
 if !(1..=100).contains(&cpu)||!(64..=16384).contains(&mib){return Err(io::Error::other("CPU 1–100%，提交内存 64–16384 MiB"))}
 unsafe{
  let job=Job(CreateJobObjectW(0,0));
  if job.0==0{return Err(io::Error::last_os_error())}
  let hard=[5u32,cpu*100];
  let cap=configure(job.0,15,&hard)?;
  let limit=Limits{flags:0x100,commit:mib*1024*1024,..Default::default()};
  let read=configure(job.0,9,&limit)?;
  if cap!=hard || read.flags&0x100==0 || read.commit!=limit.commit{return Err(io::Error::other("无法核实限制"))}
  let me=GetCurrentProcess();
  check(AssignProcessToJobObject(job.0,me))?;
  let mut inside=0;
  check(IsProcessInJob(me,job.0,&mut inside))?;
  if inside==0{return Err(io::Error::other("未加入资源限制作业"))}
  std::mem::forget(job); // Held until process exit.
  println!("Windows 作业限制已核实 · CPU {cpu}% · 提交内存 {mib} MiB");
  Ok(())
 }
}
#[test]fn layout(){assert_eq!(size_of::<Limits>(),144);assert!(apply(0,128).is_err());}
