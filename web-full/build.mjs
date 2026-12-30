import {spawnSync} from "node:child_process";
import {cpSync,mkdirSync,readFileSync,writeFileSync,rmSync} from "node:fs";
import {dirname,join,resolve} from "node:path";
import {fileURLToPath} from "node:url";
const here=dirname(fileURLToPath(import.meta.url)),root=resolve(here,".."),dist=join(here,"dist");
// Ở bản này máy chơi chạy trên máy chủ, trình duyệt chỉ vẽ bàn cờ, nên giữ bản mở được trên mọi máy.
const build=spawnSync(process.execPath,[join(root,"web-qa/build.mjs")],{stdio:"inherit",cwd:root,env:{DT_WEB_SIMD:"0",...process.env}});
if(build.status!==0)process.exit(build.status??1);
// Build output only, never a user data directory.
rmSync(dist,{recursive:true,force:true});mkdirSync(dist,{recursive:true});
cpSync(join(root,"web-qa/dist"),dist,{recursive:true});
cpSync(join(here,"static"),dist,{recursive:true});
cpSync(join(here,"client.mjs"),join(dist,"client.mjs"));
cpSync(join(here,"contribution.mjs"),join(dist,"contribution.mjs"));
console.log("Web full dev build:",dist);
