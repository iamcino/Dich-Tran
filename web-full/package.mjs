// Stage reproducible Linux test bundle from an exact, already checked out
// commit. No databases, credentials or working-tree patch are packaged.
import {mkdirSync,cpSync,writeFileSync,readFileSync,readdirSync,statSync,chmodSync,existsSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {dirname,join,resolve,relative} from 'node:path';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
const root=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const [host,intake,outArg]=process.argv.slice(2);
if(!host||!intake||!outArg)throw Error('node web-full/package.mjs <release cino-host> <release dt-web-public> <new staging dir>');
const out=resolve(outArg);if(existsSync(out))throw Error('Use a new staging directory');
const head=execFileSync('git',['rev-parse','HEAD'],{cwd:root,encoding:'utf8'}).trim();
const dirty=execFileSync('git',['status','--porcelain','--untracked-files=no'],{cwd:root,encoding:'utf8'}).trim();
if(dirty)throw Error('Build from an exact committed source tree, not staged/dirty source');
const wasm=join(root,'web-full/dist/engine.wasm'),stamp=JSON.parse(readFileSync(join(root,'web-full/dist/build.json'),'utf8'));
const qaWasm=join(root,'web-qa/dist/engine.wasm'),qaStamp=JSON.parse(readFileSync(join(root,'web-qa/dist/build.json'),'utf8'));
const hash=p=>createHash('sha256').update(readFileSync(p)).digest('hex');
if(stamp.head!==head||stamp.wasm_sha256!==hash(wasm)||stamp.kind!=='host-projection'||
   qaStamp.head!==head||qaStamp.wasm_sha256!==hash(qaWasm)||qaStamp.kind!=='local-search'||
   stamp.wasm_bytes!==statSync(wasm).size||qaStamp.wasm_bytes!==statSync(qaWasm).size||
   stamp.wasm_sha256===qaStamp.wasm_sha256||stamp.simd!==qaStamp.simd)throw Error('Rebuild both distinct dist variants at exact HEAD');
const localDir=join(root,'web-full/dist/local-engine'),localManifest=JSON.parse(readFileSync(join(localDir,'manifest.json'),'utf8'));
if(localManifest.head!==head||localManifest.model!==JSON.parse(readFileSync(join(root,'crates/engine/models/bundled.json'),'utf8')).id)throw Error('Rebuild local engine at exact HEAD');
for(const variant of ['simd','scalar']){const d=localManifest.variants?.[variant];if(!d||!(/^[a-f0-9]{64}$/).test(d.sha256)||d.file!==`local-engine-${variant}-${d.sha256}.wasm`||hash(join(localDir,d.file))!==d.sha256||statSync(join(localDir,d.file)).size!==d.bytes)throw Error('Local engine variant mismatch');}
mkdirSync(out,{recursive:true});
const copy=(src,dest)=>{const target=join(out,dest);mkdirSync(dirname(target),{recursive:true});cpSync(src,target,{recursive:true});return target;};
chmodSync(copy(resolve(host),'bin/cino-host'),0o755);chmodSync(copy(resolve(intake),'bin/dt-web-public'),0o755);
for(const p of ['web-full/dist','web-qa/dist','web-full/gateway.mjs','web-full/sessions.mjs','web-full/contribution.mjs','web-full/agent-play.mjs','web-qa/static/consent.mjs','deploy/web-public/README.md','web-full/DEPLOY-VPS.md'])copy(join(root,p),p);
writeFileSync(join(out,'release.json'),JSON.stringify({head,wasm_sha256:stamp.wasm_sha256,qa_wasm_sha256:qaStamp.wasm_sha256,local_engine:localManifest,host_sha256:hash(join(out,'bin/cino-host')),intake_sha256:hash(join(out,'bin/dt-web-public')),target:'linux-x86_64',scope:'public test, not production approval',schema:'dt-public-game-v2'},null,2)+'\n');
function walk(dir){return readdirSync(dir,{withFileTypes:true}).flatMap(x=>x.isDirectory()?walk(join(dir,x.name)):[join(dir,x.name)]).filter(p=>statSync(p).isFile());}
writeFileSync(join(out,'SHA256SUMS'),walk(out).sort().map(p=>hash(p)+'  '+relative(out,p)).join('\n')+'\n');
console.log(out,head,stamp.wasm_sha256);
