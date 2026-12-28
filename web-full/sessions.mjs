// One gateway process owns a private data root. Session credentials are random
// and only their SHA-256 directory name is stored. Expiration is separate from
// worker lifetime; legacy or unreadable directories are never silently deleted.
import {mkdir,readdir,lstat,readFile,writeFile,rename,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {randomBytes,createHash} from 'node:crypto';

const fail=(status,message)=>Object.assign(new Error(message),{status});
const key=token=>createHash('sha256').update(token).digest('hex');
const validId=name=>/^[a-f0-9]{64}$/.test(name);
export class Sessions {
 #queue=Promise.resolve();#using=new Map();#buckets=new Map();#newBucket=null;
 constructor(root,{ttlMs,maxSessions,maxStoredSessions,purgeExpired,maxRequestsPerMinute,maxNewSessionsPerMinute},workers){
  Object.assign(this,{root,ttlMs,maxSessions,maxStoredSessions,purgeExpired,maxRequestsPerMinute,maxNewSessionsPerMinute,workers});
 }
 lock(fn){const result=this.#queue.then(fn);this.#queue=result.catch(()=>{});return result;}
 async #lease(id){
  try{
   if(!(await lstat(join(this.root,id))).isDirectory())return null;
   try{const value=JSON.parse(await readFile(join(this.root,id,'lease.json'),'utf8'));return value.v===1&&Number.isSafeInteger(value.expires)&&value.expires>0?value:null;}
   catch(e){if(e.code==='ENOENT')return {legacy:true};return null;}
  }catch{return null;}
 }
 async #touch(id){
  const dir=join(this.root,id),temporary=join(dir,'lease.tmp');
  await writeFile(temporary,JSON.stringify({v:1,expires:Date.now()+this.ttlMs}),{mode:0o600});
  await rename(temporary,join(dir,'lease.json'));
 }
 #limit(bucket,max){
  const now=Date.now();if(!bucket||now-bucket.start>=60000)bucket={start:now,count:0};
  if(bucket.count>=max)throw fail(429,'rate_limited');
  bucket.count++;return bucket;
 }
 // Only known, expired, idle directories may be purged. In pilot mode without
 // an approved purge policy they remain retained, bounded by maxStoredSessions.
 async #sweep(){
  const entries=(await readdir(this.root,{withFileTypes:true})).filter(d=>d.isDirectory()&&validId(d.name));
  let active=0,stored=entries.length;
  for(const entry of entries){
   const id=entry.name,lease=await this.#lease(id);
   if(!lease||lease.legacy||lease.expires>Date.now()||this.#using.has(id)){active++;continue;}
   await this.workers.closeIdle(id);
   if(this.workers.has(id)){active++;continue;}
   this.#buckets.delete(id);
   if(this.purgeExpired){await rm(join(this.root,id),{recursive:true,force:false});stored--;}
  }
  return {active,stored};
 }
 sweep(){return this.lock(()=>this.#sweep());}
 reapIdle(visit){return this.lock(async()=>{
  await visit(id=>this.#using.has(id));
  return this.#sweep();
 });}
 async acquire(token,create){
  return this.lock(async()=>{
   let id=token?key(token):null,lease=id?await this.#lease(id):null;
   if(lease&&!lease.legacy&&lease.expires<=Date.now()&&!this.#using.has(id))lease=null;
   if(!lease){
    if(!create)throw fail(401,'session_required');
    const {active,stored}=await this.#sweep();
    if(active>=this.maxSessions||stored>=this.maxStoredSessions)throw fail(503,'session_capacity');
    this.#newBucket=this.#limit(this.#newBucket,this.maxNewSessionsPerMinute);
    token=randomBytes(32).toString('hex');id=key(token);
    await mkdir(join(this.root,id),{mode:0o700});
   }
   this.#buckets.set(id,this.#limit(this.#buckets.get(id),this.maxRequestsPerMinute));
   await this.#touch(id);
   this.#using.set(id,(this.#using.get(id)||0)+1);
   let released=false;
   return {id,token,release:()=>this.lock(async()=>{
    if(released)return;released=true;
    try{await this.#touch(id);}finally{
     const count=this.#using.get(id)-1;if(count)this.#using.set(id,count);else this.#using.delete(id);
    }
   })};
  });
 }
}
