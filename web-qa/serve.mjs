// Local QA only, loopback. Deploy dist with a static host for remote use.
import {createServer} from "node:http";
import {createReadStream,statSync} from "node:fs";
import {dirname,join,resolve,extname,sep} from "node:path";
import {fileURLToPath} from "node:url";
const root=join(dirname(fileURLToPath(import.meta.url)),"dist");
const mime={".html":"text/html; charset=utf-8",".js":"application/javascript",".css":"text/css",".wasm":"application/wasm",".ttf":"font/ttf",".png":"image/png",".txt":"text/plain"};
const server=createServer((req,res)=>{
  let path;try{path=resolve(root,"."+decodeURIComponent(new URL(req.url,"http://127.0.0.1").pathname));}catch{res.writeHead(400).end();return;}
  if(path===root)path=join(root,"index.html");
  if(!path.startsWith(root+sep)){res.writeHead(403).end();return;}
  try{if(!statSync(path).isFile())throw new Error();res.writeHead(200,{"Content-Type":mime[extname(path)]||"application/octet-stream"});createReadStream(path).pipe(res);}catch{res.writeHead(404).end();}
});
server.listen(4173,"127.0.0.1",()=>console.log("Dịch Trận web: http://127.0.0.1:4173/"));
