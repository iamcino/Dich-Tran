import {spawnSync} from "node:child_process";
import {cpSync,rmSync,mkdirSync,readFileSync} from "node:fs";
import {dirname,join,resolve} from "node:path";
import {fileURLToPath} from "node:url";
const here=dirname(fileURLToPath(import.meta.url)),root=resolve(here,".."),dist=join(here,"dist");
// Preserve the independently playable QA artifact. Full builds only the
// presentation/rules/audio adapter; no browser search or embedded net.
for(const args of [[],["--projection"]]){
 const build=spawnSync(process.execPath,[join(root,"web-qa/build.mjs"),...args],{stdio:"inherit",cwd:root});
 if(build.status!==0)process.exit(build.status??1);
}
cpSync(join(here,"static"),dist,{recursive:true});
cpSync(join(here,"client.mjs"),join(dist,"client.mjs"));
cpSync(join(here,"contribution.mjs"),join(dist,"contribution.mjs"));
// Offline-only entry points expect dt_engine_move; do not ship broken copies
// alongside the projection. The local-search artifact remains in web-qa/dist.
for(const name of ["app.js","worker.js"])rmSync(join(dist,name),{force:true});
// Build and stage the independent lazy engine, not the QA renderer+search bundle.
const local=join(root,"web-local-engine"),result=spawnSync(process.execPath,[join(local,"build.mjs")],{stdio:"inherit",cwd:root});if(result.status!==0)process.exit(result.status??1);
const localDist=join(dist,"local-engine");rmSync(localDist,{recursive:true,force:true});mkdirSync(localDist,{recursive:true});
const m=JSON.parse(readFileSync(join(local,"static/manifest.json"),"utf8"));
for(const file of ["local-client.mjs","local-worker.mjs","wasi.js","manifest.json",...Object.values(m.variants).map(v=>v.file)])cpSync(join(local,"static",file),join(localDist,file));
console.log("Web full dev build:",dist);
