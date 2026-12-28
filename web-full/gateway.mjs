// Dịch Trận web-full transport, independent from the static-only Web QA.
// The native Host is authoritative. No game, clock, scoring or Cờ úp rules here.
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {randomBytes,createHash} from 'node:crypto';
import {mkdir,stat,readdir} from 'node:fs/promises';
import {isAbsolute,join,resolve,sep,extname} from 'node:path';
import {createReadStream} from 'node:fs';
import {fileURLToPath} from 'node:url';
const WHO='web-player';
const ALLOWED=new Set(['create','get_state','history','list','move','pause','resume','undo','resign','offer_draw','answer_draw','engine_move','hint','create_co_up','list_co_up','view','view_history','capabilities','puzzles','attempts','start_attempt','attempt','command_attempt','attempt_hint','study','assess','attempt_report','review_game','game_report','profile']);
const MIME={'.html':'text/html; charset=utf-8','.js':'application/javascript','.mjs':'application/javascript','.css':'text/css','.wasm':'application/wasm','.png':'image/png','.webp':'image/webp','.ttf':'font/ttf','.txt':'text/plain; charset=utf-8','.json':'application/json'};
const asError=(status,message)=>Object.assign(new Error(message),{status});
function normalize(value){
 if(!value||typeof value!=='object'||Array.isArray(value)||!ALLOWED.has(value.op))throw asError(400,'op_not_allowed');
 const command=structuredClone(value);
 // Same-device play or an engine seat. Identities are never chosen by a browser.
 if(['create','create_co_up'].includes(command.op)){
  if(!command.setup||typeof command.setup!=='object'||Array.isArray(command.setup))throw asError(400,'bad_setup');
  command.setup.red=WHO;command.setup.black=WHO;
 }
 // Always a public projected view on a shared screen. Never access private history.
 if(['view','view_history'].includes(command.op))command.viewer='public';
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
const digest=token=>createHash('sha256').update(token).digest('hex');
function json(res,status,result){
 if(res.destroyed)return;
 res.writeHead(status,{'Content-Type':'application/json','Cache-Control':'no-store','X-Content-Type-Options':'nosniff'}).end(JSON.stringify(result));
}
class WorkerHost {
 #active=null;#lines='';#closed=false;#exit;
 constructor(exe,path,timeoutMs,onExit){
  this.last=Date.now();this.timeoutMs=timeoutMs;
  this.proc=spawn(exe,[path,WHO],{stdio:['pipe','pipe','ignore'],windowsHide:true});
  this.#exit=new Promise(resolveExit=>{
   this.proc.once('close',()=>{this.#closed=true;this.#fail(asError(503,'host_closed'));onExit();resolveExit();});
   this.proc.once('error',()=>{this.#closed=true;this.#fail(asError(503,'host_unavailable'));});
  });
  this.proc.stdin.on('error',()=>this.#fail(asError(503,'host_write_failed')));
  this.proc.stdout.setEncoding('utf8');
  this.proc.stdout.on('data',part=>{
   this.#lines+=part;if(this.#lines.length>12*1024*1024){this.#fail(asError(502,'host_response_limit'));this.proc.kill();return;}
   const newline=this.#lines.indexOf('\n');if(newline<0)return;
   const line=this.#lines.slice(0,newline);this.#lines=this.#lines.slice(newline+1);
   const pending=this.#active;
   if(!pending||this.#lines.trim()){this.#fail(asError(502,'unexpected_host_output'));this.proc.kill();return;}
   clearTimeout(pending.timer);this.#active=null;this.last=Date.now();
   try{pending.resolve(JSON.parse(line));}catch{pending.reject(asError(502,'invalid_host_reply'));this.proc.kill();}
  });
 }
 #fail(err){const a=this.#active;if(a){clearTimeout(a.timer);this.#active=null;a.reject(err);}}
 get busy(){return !!this.#active}
 send(command){
  if(this.#closed)throw asError(503,'host_closed');
  if(this.#active)throw asError(409,'host_busy'); // client waits for the in-flight request
  this.last=Date.now();
  return new Promise((resolve,reject)=>{
   const timer=setTimeout(()=>{this.#fail(asError(504,'host_timed_out'));this.proc.kill();},this.timeoutMs);
   this.#active={resolve,reject,timer};
   this.proc.stdin.write(JSON.stringify(command)+'\n',err=>{if(err)this.#fail(asError(503,'host_write_failed'));});
  });
 }
 async close(){
  if(!this.#closed){this.proc.stdin.end();const kill=setTimeout(()=>this.proc.kill(),5000);kill.unref();await this.#exit;clearTimeout(kill);}
 }
}
export async function createGateway({exe,dataRoot,dist,origin,port=0,maxWorkers=4,maxSessions=64,idleMs=300000,timeoutMs=120000}){
 if(!isAbsolute(exe)||!isAbsolute(dataRoot)||!isAbsolute(dist))throw new Error('Use absolute paths for executable, private data and static files.');
 // Data must never be below the static files directory.
 const data=resolve(dataRoot),root=resolve(dist);
 if(data===root||data.startsWith(root+sep)||root.startsWith(data+sep))throw new Error('Static and private data roots must be distinct.');
 await mkdir(data,{recursive:true,mode:0o700});
 const workers=new Map(),starting=new Map();
 let reserving=0;
 let validatedOrigin=origin;
 async function existing(token){
  if(!token)return null;
  const id=digest(token);
  try{if((await stat(join(data,id))).isDirectory())return id;}catch{}
  return null;
 }
 async function worker(id){
  if(workers.has(id))return workers.get(id);
  if(starting.has(id))return starting.get(id);
  if(workers.size+starting.size>=maxWorkers)throw asError(503,'capacity_busy');
  const p=Promise.resolve().then(()=>{
   const w=new WorkerHost(exe,join(data,id,'games.sqlite'),timeoutMs,()=>{if(workers.get(id)===w)workers.delete(id);});
   workers.set(id,w);return w;
  });
  starting.set(id,p);try{return await p;}finally{starting.delete(id);}
 }
 const server=createServer(async(req,res)=>{
  try{
   const path=new URL(req.url,'http://local').pathname;
   if(path.startsWith('/api/')){
    if(req.method!=='POST')throw asError(405,'post_required');
    if(req.headers.origin!==validatedOrigin)throw asError(403,'origin_denied');
    const request=await body(req);
    let token=tokenOf(req),id=await existing(token);
    if(path==='/api/session'){
     if(!id){
      // Reserve at most the configured number of guest sessions.
      const entries=(await readdir(data)).filter(n=>/^[a-f0-9]{64}$/.test(n));
      if(entries.length+reserving>=maxSessions)throw asError(503,'session_capacity');
      reserving++;
      try{token=randomBytes(32).toString('hex');id=digest(token);await mkdir(join(data,id),{mode:0o700});}finally{reserving--;}
     }
     res.setHeader('Set-Cookie',`dt_web_session=${token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000${validatedOrigin.startsWith('https:')?'; Secure':''}`);
     // No token or local path is exposed to JavaScript.
     return json(res,200,{authenticated:true,mode:'guest',host:'native'});
    }
    if(path!=='/api/host')throw asError(404,'not_found');
    if(!id)throw asError(401,'session_required');
    const command=normalize(request),w=await worker(id);
    const result=await w.send(command);
    // Preserve protocol receipts exactly, including errors and stale revisions.
    return json(res,200,result);
   }
   if(req.method!=='GET'&&req.method!=='HEAD')throw asError(405,'get_required');
   let file=resolve(root,'.'+decodeURIComponent(path));
   if(file===root)file=join(root,'index.html');
   if(!file.startsWith(root+sep))throw asError(403,'path_denied');
   const info=await stat(file).catch(()=>null);if(!info?.isFile())throw asError(404,'not_found');
   res.writeHead(200,{'Content-Type':MIME[extname(file)]||'application/octet-stream','X-Content-Type-Options':'nosniff','Referrer-Policy':'no-referrer','Cache-Control':'no-cache'});
   if(req.method==='HEAD')return res.end();
   createReadStream(file).on('error',()=>res.destroy()).pipe(res);
  }catch(error){json(res,error.status||500,{gateway_error:error.status?error.message:'server_error'});}
 });
 server.requestTimeout=timeoutMs+10000;
 // Never recycle a busy Host; close stdin allows Host to pause and flush.
 const reaper=setInterval(()=>{for(const w of workers.values())if(!w.busy&&Date.now()-w.last>=idleMs)void w.close();},Math.min(60000,idleMs));reaper.unref();
 await new Promise((ok,fail)=>{server.once('error',fail);server.listen(port,'127.0.0.1',ok);});
 const url='http://127.0.0.1:'+server.address().port;
 validatedOrigin ||=url;
 return {url,async close(){clearInterval(reaper);await Promise.all([...workers.values()].map(w=>w.close()));await new Promise(ok=>server.close(ok));}};
}
if(process.argv[1]&&resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 const [exe,dataRoot,dist]=process.argv.slice(2);
 if(!exe||!dataRoot||!dist){console.error('node web-full/gateway.mjs <cino-host binary> <private data dir> <web dist>');process.exit(2);}
 const gateway=await createGateway({exe:resolve(exe),dataRoot:resolve(dataRoot),dist:resolve(dist),origin:process.env.DT_WEB_ORIGIN,port:Number(process.env.DT_WEB_PORT||4174)});
 console.log('Dịch Trận full gateway (loopback): '+gateway.url);
 for(const signal of ['SIGINT','SIGTERM'])process.once(signal,()=>void gateway.close().then(()=>process.exit(0)));
}
