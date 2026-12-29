// Exercise the production app.js event handlers and real worker.js/WASM in Node.
// Only browser presentation APIs are shimmed: no chess state or moves are mocked.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {Worker as NodeWorker} from "node:worker_threads";
import {WASI} from "node:wasi";
import {setTimeout as sleep} from "node:timers/promises";

const uploads=[];
const fileFetch = async (url,options) => {
 if(url==="./build.json")return new Response(readFileSync(new URL("./dist/build.json",import.meta.url)));
 if(url==="/api/v1/submissions"){uploads.push(JSON.parse(options.body));return new Response('{"status":"already_exists"}',{status:200});}
 return new Response(readFileSync(new URL(url)));
};
globalThis.fetch = fileFetch;
const workers = new Set();
class BrowserWorker {
  constructor(url) {
    const source = `
      import {parentPort} from 'node:worker_threads';
      import {readFileSync} from 'node:fs';
      globalThis.fetch = async url => new Response(readFileSync(new URL(url)));
      globalThis.self = {postMessage: value => parentPort.postMessage(value)};
      await import(${JSON.stringify(url.href)});
      parentPort.on('message', data => self.onmessage({data}));
    `;
    this.worker = new NodeWorker(new URL("data:text/javascript,"+encodeURIComponent(source)));
    workers.add(this);
    this.worker.on("message", data => this.onmessage?.({data}));
    this.worker.on("error", error => this.onerror?.(error));
  }
  postMessage(data) { this.worker.postMessage(data); }
  terminate() { workers.delete(this); return this.worker.terminate(); }
}
globalThis.Worker = BrowserWorker;
class Element {
  constructor(value="") {
    this.value=value; this.disabled=false; this.children=[]; this.handlers={}; this.dataset={}; this.hidden=false;
    this.classList={toggle(){}};
  }
  addEventListener(type, fn){this.handlers[type]=fn;}
  // Intentionally dispatch even when disabled to exercise the handler's own gate.
  dispatch(type,event={}){this.handlers[type]?.(event);}
  replaceChildren(){this.children=[];}
  append(child){this.children.push(child);}
  getBoundingClientRect(){return {width:320,height:320,left:0,top:0};}
  getContext(){return {putImageData(){}};}
}
const elements=new Map();
const el=id=>{if(!elements.has(id))elements.set(id,new Element());return elements.get(id);};
el("mode").value="machine";
globalThis.document={getElementById:el,createElement:()=>new Element()};
globalThis.localStorage={getItem:()=>null,setItem(){}};
globalThis.devicePixelRatio=1;
globalThis.ImageData=class {};
globalThis.ResizeObserver=class {observe(){}};
const wasi=new WASI({version:"preview1",args:[],env:{},preopens:{}});
const instance=new WebAssembly.Instance(new WebAssembly.Module(readFileSync(new URL("./dist/engine.wasm",import.meta.url))),wasi.getImportObject());
wasi.initialize(instance);
const probe=instance.exports;
const history=()=>el("history").children.filter(li=>li.value).map(li=>li.textContent);
const waitFor=async predicate=>{
  const deadline=Date.now()+30000;
  while(!predicate()){assert.ok(Date.now()<deadline,"timeout: "+el("status").textContent);await sleep(25);}
};
const key=key=>el("board").dispatch("keydown",{key,preventDefault(){}});
const square=coord=>(9-Number(coord[1]))*9+coord.charCodeAt(0)-97;
let focus,flipped;
function at(sq) {
  while(focus%9!==sq%9){const right=focus%9<sq%9;key(right!==flipped?"ArrowRight":"ArrowLeft");focus+=right?1:-1;}
  while(Math.floor(focus/9)!==Math.floor(sq/9)){const down=Math.floor(focus/9)<Math.floor(sq/9);key(down!==flipped?"ArrowDown":"ArrowUp");focus+=down?9:-9;}
  key("Enter");
}
function start(mode,side,rule=0) {
  el("mode").value=mode;el("side").value=side;el("rule").value=String(rule);el("level").value="0";
  el("new").dispatch("click");
  flipped=mode==="machine"&&side==="black";focus=flipped?4:85;
}
function currentLegalMove() {
  probe.dt_reset(0);
  for(const line of history()){const [from,to]=line.split(" → ");assert.equal(probe.dt_apply_move(square(from),square(to)),1);}
  const move=probe.dt_engine_move(0);assert.notEqual(move,65535);return [move>>>7,move&127];
}
try {
  await import("./dist/app.js");
  assert.equal(el("loading").hidden,true);
  start("machine","black");
  assert.equal(el("undo").disabled,true);
  await waitFor(()=>history().length===1&&el("status").textContent.startsWith("Xanh"));
  const opening=history()[0];
  assert.equal(el("undo").disabled,true,"must not undo the machine-only opening");
  el("undo").dispatch("click"); // Force the handler even though the button is disabled.
  assert.deepEqual(history(),[opening]);
  const [from,to]=currentLegalMove();at(from);at(to);
  assert.equal(el("undo").disabled,true,"cannot undo while the worker is thinking");
  await waitFor(()=>history().length===3&&el("status").textContent.startsWith("Xanh"));
  assert.equal(el("undo").disabled,false);
  el("undo").dispatch("click");
  assert.deepEqual(history(),[opening]);
  assert.equal(el("undo").disabled,true);
  assert.ok(el("status").textContent.startsWith("Xanh"));

  start("machine","red");at(70);at(67);
  await waitFor(()=>history().length===2&&el("status").textContent.startsWith("Đỏ"));
  el("undo").dispatch("click");assert.deepEqual(history(),[]);
  assert.equal(el("undo").disabled,true);
  assert.ok(el("status").textContent.startsWith("Đỏ"));
  start("local","red");at(70);at(67);
  assert.equal(el("undo").disabled,false);el("undo").dispatch("click");assert.deepEqual(history(),[]);
  start("local","red",1);at(70);at(67);
  assert.equal(el("undo").disabled,true);el("undo").dispatch("click");assert.equal(history().length,1);
  // Consent chỉ hiện sau ván kết thúc; đang chơi thì ẩn và công tắc tắt.
  assert.equal(el("consent").hidden,true);
  assert.equal(el("consentToggle").checked,false);
  // The real repetition ends a local game; both players must affirm.
  start("local","red");for(const m of ["b0c2","b9c7","c2b0","c7b9","b0c2","b9c7","c2b0","c7b9"]){at(square(m.slice(0,2)));at(square(m.slice(2)));}
  await waitFor(()=>el("consent").hidden===false);assert.equal(el("status").textContent,"Hòa cờ");assert.equal(el("resultBanner").hidden,false);assert.equal(el("resultTitle").textContent,"Hòa cờ");assert.equal(el("resultBanner").dataset.tone,"draw");el("resultClose").dispatch("click");assert.equal(el("resultBanner").hidden,true);
  assert.equal(el("undo").disabled,true);assert.equal(uploads.length,0);
  el("consentSend").dispatch("click");assert.equal(uploads.length,0);
  el("consentRedActor").value="agent";el("consentRedActor").dispatch("change");el("consentBlackActor").value="human";el("consentBlackActor").dispatch("change");
  el("consentToggle").checked=true;el("consentToggle").dispatch("change");el("consentRed").checked=true;el("consentRed").dispatch("change");
  el("consentSend").dispatch("click");assert.equal(uploads.length,0);
  el("consentBlack").checked=true;el("consentBlack").dispatch("change");assert.equal(el("consentSend").disabled,false);
  el("consentSend").dispatch("click");await waitFor(()=>el("consentStatus").textContent.includes("không tạo đóng góp mới"));
  assert.equal(uploads.length,1);assert.equal(uploads[0].moves.length,8);assert.equal(uploads[0].schema,"dt-public-game-v2");assert.deepEqual(uploads[0].actors,{red:"agent",black:"human"});assert.equal(uploads[0].consent,true);assert.equal(el("consentSend").disabled,true);
  assert.ok(!el("consentStatus").textContent.includes("biên nhận"));
  el("consentSend").dispatch("click");assert.equal(uploads.length,1);
  console.log("PASS: app.js + worker.js: Xanh giữ nước mở đầu máy, đi lại cặp nước, Đỏ/hai người/thi đấu");
} finally {await Promise.all([...workers].map(worker=>worker.terminate()));}
