// Dịch Trận web-full transport, independent from the static-only Web QA.
// The native Host is authoritative. No game, clock, scoring or Cờ úp rules here.
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {mkdir,stat,realpath} from 'node:fs/promises';
import {Sessions} from './sessions.mjs';
import {isAbsolute,join,resolve,sep,extname} from 'node:path';
import {createReadStream} from 'node:fs';
import {fileURLToPath} from 'node:url';
const WHO='web-player';
const ALLOWED=new Set(['create','get_state','history','list','move','pause','resume','undo','resign','offer_draw','answer_draw','engine_move','co_up_engine_move','hint','create_co_up','list_co_up','view','view_history','capabilities','puzzles','attempts','start_attempt','attempt','command_attempt','attempt_hint','study','assess','attempt_report','review_game','game_report','profile']);
const MIME={'.html':'text/html; charset=utf-8','.js':'application/javascript','.mjs':'application/javascript','.css':'text/css','.wasm':'application/wasm','.gz':'application/gzip','.png':'image/png','.webp':'image/webp','.ttf':'font/ttf','.txt':'text/plain; charset=utf-8','.json':'application/json','.mp3':'audio/mpeg'};
const asError=(status,message)=>Object.assign(new Error(message),{status});
function normalize(value){
 if(!value||typeof value!=='object'||Array.isArray(value)||!ALLOWED.has(value.op))throw asError(400,'op_not_allowed');
 const command=structuredClone(value);
 // Same-device play or an engine seat. Identities are never chosen by a browser.
 if(['create','create_co_up'].includes(command.op)){
  if(!command.setup||typeof command.setup!=='object'||Array.isArray(command.setup))throw asError(400,'bad_setup');
  command.setup.red=WHO;command.setup.black=WHO;
 }
 // Default view is resolved by Host from the authenticated guest and seats.
 // Two local seats => public. One human seat => its own view only. Explicit
 // viewer overrides from the browser are never honored (public only).
 if(['view','view_history'].includes(command.op)&&Object.hasOwn(command,'viewer'))command.viewer='public';
 if(command.op==='start_attempt'){
  if(!command.start||typeof command.start!=='object'||Array.isArray(command.start))throw asError(400,'bad_attempt');
  command.start.profile_id=WHO;
 }
 return command;
}
async function body(req,limit=16384){
 if(!/^application\/json(?:\s*;|$)/i.test(req.headers['content-type']||''))throw asError(415,'json_required');
 if(+req.headers['content-length']>limit)throw asError(413,'body_too_large');
 let size=0,chunks=[];
 for await(const chunk of req){size+=chunk.length;if(size>limit)throw asError(413,'body_too_large');chunks.push(chunk);}
 try{return JSON.parse(Buffer.concat(chunks).toString('utf8'));}catch{throw asError(400,'invalid_json');}
}
function tokenOf(req){
 const pairs=(req.headers.cookie||'').split(';').map(x=>x.trim()).filter(x=>x.startsWith('dt_web_session='));
 if(pairs.length!==1)return null;
 const token=pairs[0].slice('dt_web_session='.length);
 return /^[a-f0-9]{64}$/.test(token)?token:null;
}
function json(res,status,result){
 if(res.destroyed)return;
 res.writeHead(status,{'Content-Type':'application/json','Cache-Control':'no-store','X-Content-Type-Options':'nosniff'}).end(JSON.stringify(result));
}
class WorkerHost {
 #active=null;#lines='';#closed=false;#broken=false;#closing=null;#exit;
 constructor(exe,path,timeoutMs,engineCores,onExit){
  this.last=Date.now();this.timeoutMs=timeoutMs;
  this.proc=spawn(exe,[path,WHO],{stdio:['pipe','pipe','ignore'],windowsHide:true,env:{...process.env,DT_ENGINE_CORES:String(engineCores)}});
  this.#exit=new Promise(resolveExit=>{
   this.proc.once('close',()=>{this.#closed=true;this.#fail(asError(503,'host_closed'));onExit();resolveExit();});
   this.proc.once('error',()=>{this.#closed=true;this.#fail(asError(503,'host_unavailable'));});
  });
  this.proc.stdin.on('error',()=>this.#fail(asError(503,'host_write_failed')));
  this.proc.stdout.setEncoding('utf8');
  this.proc.stdout.on('data',part=>{
   this.#lines+=part;if(this.#lines.length>12*1024*1024){this.#broken=true;this.#fail(asError(502,'host_response_limit'));this.proc.kill();return;}
   const newline=this.#lines.indexOf('\n');if(newline<0)return;
   const line=this.#lines.slice(0,newline);this.#lines=this.#lines.slice(newline+1);
   const pending=this.#active;
   if(!pending||this.#lines.trim()){this.#broken=true;this.#fail(asError(502,'unexpected_host_output'));this.proc.kill();return;}
   clearTimeout(pending.timer);this.#active=null;this.last=Date.now();
   try{pending.resolve(JSON.parse(line));}catch{this.#broken=true;pending.reject(asError(502,'invalid_host_reply'));this.proc.kill();}
  });
 }
 #fail(err){const a=this.#active;if(a){clearTimeout(a.timer);this.#active=null;a.reject(err);}}
 get busy(){return !!this.#active}
 send(command){
  if(this.#closed||this.#broken||this.#closing)throw asError(503,'host_closed');
  if(this.#active)throw asError(409,'host_busy'); // client waits for the in-flight request
  this.last=Date.now();
  return new Promise((resolve,reject)=>{
   const timer=setTimeout(()=>{this.#broken=true;this.#fail(asError(504,'host_timed_out'));this.proc.kill();},this.timeoutMs);
   this.#active={resolve,reject,timer};
   this.proc.stdin.write(JSON.stringify(command)+'\n',err=>{if(err)this.#fail(asError(503,'host_write_failed'));});
  });
 }
 async close(){
  if(this.#closing)return this.#closing;
  if(!this.#closed)this.#closing=(async()=>{this.proc.stdin.end();const kill=setTimeout(()=>this.proc.kill(),5000);kill.unref();await this.#exit;clearTimeout(kill)})();
  return this.#closing;
 }
}
export async function createGateway({exe,dataRoot,dist,origin,port=0,maxWorkers=4,engineCores=8,maxSessions=64,idleMs=300000,timeoutMs=120000,sessionTtlMs=2592000000,purgeExpired=false,maxStoredSessions=maxSessions*2,maxRequestsPerMinute=300,maxNewSessionsPerMinute=30,publicIntake=false}){
 if(!isAbsolute(exe)||!isAbsolute(dataRoot)||!isAbsolute(dist))throw new Error('Use absolute paths for executable, private data and static files.');
 // Data must never be below the static files directory.
 const data=resolve(dataRoot),root=resolve(dist);
 if(!Number.isSafeInteger(sessionTtlMs)||sessionTtlMs<100||[maxSessions,maxStoredSessions,maxWorkers,engineCores,idleMs,timeoutMs,maxRequestsPerMinute,maxNewSessionsPerMinute].some(x=>!Number.isSafeInteger(x)||x<1)||maxStoredSessions<maxSessions)throw new Error("Invalid session limits");
 if(data===root||data.startsWith(root+sep)||root.startsWith(data+sep))throw new Error('Static and private data roots must be distinct.');
 await mkdir(data,{recursive:true,mode:0o700});
 const workers=new Map(),starting=new Map();
 let validatedOrigin=origin;
 const sessions=new Sessions(data,{ttlMs:sessionTtlMs,maxSessions,maxStoredSessions,purgeExpired,maxRequestsPerMinute,maxNewSessionsPerMinute},{
  has:id=>workers.has(id)||starting.has(id),
  closeIdle:async id=>{const w=workers.get(id);if(w&&!w.busy)await w.close();}
 });
 async function worker(id){
  if(workers.has(id))return workers.get(id);
  if(starting.has(id))return starting.get(id);
  if(workers.size+starting.size>=maxWorkers)throw asError(503,'capacity_busy');
  const p=Promise.resolve().then(()=>{
   const w=new WorkerHost(exe,join(data,id,'games.sqlite'),timeoutMs,engineCores,()=>{if(workers.get(id)===w)workers.delete(id);});
   workers.set(id,w);return w;
  });
  starting.set(id,p);try{return await p;}finally{starting.delete(id);}
 }
 const server=createServer(async(req,res)=>{
  let lease;
  try{
   const path=new URL(req.url,'http://local').pathname;
   if(path.startsWith('/api/')){
    if(req.method!=='POST')throw asError(405,'post_required');
    if(req.headers.origin!==validatedOrigin)throw asError(403,'origin_denied');
    const request=await body(req);
    if(!['/api/session','/api/host'].includes(path))throw asError(404,'not_found');
    lease=await sessions.acquire(tokenOf(req),path==='/api/session');
    const {token,id}=lease;
    res.setHeader('Set-Cookie',`dt_web_session=${token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=${Math.ceil(sessionTtlMs/1000)}${validatedOrigin.startsWith('https:')?'; Secure':''}`);
    if(path==='/api/session')return json(res,200,{authenticated:true,mode:'guest',host:'native',public_intake:publicIntake===true});
    const command=normalize(request),w=await worker(id);
    const result=await w.send(command);
    // Preserve protocol receipts exactly, including errors and stale revisions.
    return json(res,200,result);
   }
   if(req.method!=='GET'&&req.method!=='HEAD')throw asError(405,'get_required');
   let file=resolve(root,'.'+decodeURIComponent(path));
   if(file===root)file=join(root,'index.html');
   if(!file.startsWith(root+sep))throw asError(403,'path_denied');
   const actual=await realpath(file).catch(()=>null);if(!actual||!actual.startsWith(root+sep))throw asError(404,'not_found');
   const info=await stat(actual).catch(()=>null);if(!info?.isFile())throw asError(404,'not_found');
   res.writeHead(200,{'Content-Type':MIME[extname(file)]||'application/octet-stream','X-Content-Type-Options':'nosniff','Referrer-Policy':'no-referrer','Cache-Control':/^\/local-engine\/local-engine-(simd|scalar)-[a-f0-9]{64}\.wasm$/.test(path)||/^\/bevy\/bevy-(webgpu|webgl2)-[a-f0-9]{64}\.wasm\.gz$/.test(path)?'public, max-age=31536000, immutable':'no-cache','Permissions-Policy':'camera=(), microphone=(), geolocation=()',
    'Content-Security-Policy':"default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; worker-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'"+(validatedOrigin.startsWith('https:')?"; frame-ancestors 'none'":"")});
   if(req.method==='HEAD')return res.end();
   createReadStream(actual).on('error',()=>res.destroy()).pipe(res);
  }catch(error){json(res,error.status||500,{gateway_error:error.status?error.message:'server_error'});}
  finally{if(lease)await lease.release().catch(()=>{});}
 });
 server.requestTimeout=timeoutMs+10000;
 // Never recycle a busy Host; close stdin allows Host to pause and flush.
 const reaper=setInterval(()=>void sessions.reapIdle(async inUse=>{for(const [id,w] of workers)if(!inUse(id)&&!w.busy&&Date.now()-w.last>=idleMs)await w.close();}).catch(()=>{}),Math.min(60000,idleMs));reaper.unref();
 await new Promise((ok,fail)=>{server.once('error',fail);server.listen(port,'127.0.0.1',ok);});
 const url='http://127.0.0.1:'+server.address().port;
 validatedOrigin ||=url;
 return {url,async close(){clearInterval(reaper);await new Promise(ok=>server.close(ok));await sessions.lock(async()=>{await Promise.all([...workers.values()].map(w=>w.close()));});}};
}
if(process.argv[1]&&resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 const [exe,dataRoot,dist]=process.argv.slice(2);
 if(!exe||!dataRoot||!dist){console.error('node web-full/gateway.mjs <cino-host binary> <private data dir> <web dist>');process.exit(2);}
 const gateway=await createGateway({exe:resolve(exe),dataRoot:resolve(dataRoot),dist:resolve(dist),origin:process.env.DT_WEB_ORIGIN,port:Number(process.env.DT_WEB_PORT||4174),purgeExpired:process.env.DT_WEB_PURGE_EXPIRED==='1',sessionTtlMs:Number(process.env.DT_WEB_TTL_DAYS||30)*86400000,maxWorkers:Number(process.env.DT_WEB_MAX_WORKERS||4),engineCores:Number(process.env.DT_WEB_ENGINE_CORES||8),maxSessions:Number(process.env.DT_WEB_MAX_SESSIONS||64),publicIntake:process.env.DT_WEB_PUBLIC_INTAKE==='1'});
 console.log('Dịch Trận full gateway (loopback): '+gateway.url);
 for(const signal of ['SIGINT','SIGTERM'])process.once(signal,()=>void gateway.close().then(()=>process.exit(0)));
}
