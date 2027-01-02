import {spawnSync} from "node:child_process";
import {cpSync,mkdirSync,readFileSync,writeFileSync,rmSync} from "node:fs";
import {createHash} from "node:crypto";
import {dirname,join,resolve} from "node:path";
import {fileURLToPath} from "node:url";
const here=dirname(fileURLToPath(import.meta.url)),root=resolve(here,"..");
const args=process.argv.slice(2),projection=args.length===1&&args[0]==="--projection";
if(args.length&&!projection)throw Error("node web-qa/build.mjs [--projection]");
const target=process.env.CARGO_TARGET_DIR?resolve(process.env.CARGO_TARGET_DIR):join(here,"target");
// Ở trang này máy chơi chạy ngay trong trình duyệt, nên dựng với lệnh SIMD: nhanh gấp hơn hai lần,
// nhưng Safari trước 16.4 không mở được. `DT_WEB_SIMD=0` dựng bản mở được trên mọi máy.
const simd=process.env.DT_WEB_SIMD!=="0";
const flags=simd?{CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS:"-C target-feature=+simd128"}:{};
const res=spawnSync("cargo",["+1.95.0","build","--locked","--target","wasm32-wasip1","--release","--manifest-path",join(here,"Cargo.toml"),...(projection?["--no-default-features"]:[])],{cwd:here,stdio:"inherit",env:{...process.env,...flags,CARGO_TARGET_DIR:target}});
if(res.status!==0)process.exit(res.status??1);
const dist=projection?join(root,"web-full/dist"):join(here,"dist");
// Output directory is rebuilt only after compilation succeeds.
rmSync(dist,{recursive:true,force:true});mkdirSync(dist,{recursive:true});
cpSync(join(here,"static"),dist,{recursive:true});
cpSync(join(here,"static","privacy.html"),join(dist,"privacy.html"));
cpSync(join(target,"wasm32-wasip1","release","dt_web_qa.wasm"),join(dist,"engine.wasm"));
const files= [["Men-Su-48.png","logo.png"],["Men-Su-512.png","logo-full.png"],["fonts/DichTranThuTich-Medium.ttf","thutich.ttf"],["fonts/DichTranThuTich-SemiBold.ttf","thutich-bold.ttf"],["fonts/OFL-Thu-Tich.txt","OFL-Thu-Tich.txt"]];
for(const [file,name] of files)cpSync(join(root,"assets","brand",file),join(dist,name));
cpSync(join(root,"crates/audio/assets/VOICE-CREDITS.md"),join(dist,"VOICE-CREDITS.md"));
// Replace generated music assets, including files retired since the last build.
rmSync(join(dist,"music"),{recursive:true,force:true});
cpSync(join(root,"crates/audio/assets/music"),join(dist,"music"),{recursive:true});
const revision=spawnSync("git",["rev-parse","HEAD"],{cwd:root,encoding:"utf8"}).stdout?.trim();
const head=/^[0-9a-f]{40}$/.test(revision||"")?revision:"local";
const index=join(dist,"index.html");
if(!projection)writeFileSync(index,readFileSync(index,"utf8").replace("QA · SOURCE","QA · "+head.slice(0,7)));
const wasm=readFileSync(join(dist,"engine.wasm"));
writeFileSync(join(dist,"build.json"),JSON.stringify({head,wasm_sha256:createHash("sha256").update(wasm).digest("hex"),wasm_bytes:wasm.length,simd,kind:projection?"host-projection":"local-search"},null,2)+"\n");
console.log("Bản web: "+dist);
