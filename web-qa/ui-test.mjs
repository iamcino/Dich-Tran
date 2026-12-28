// Exercise the production app.js event handlers and real worker.js/WASM in Node.
// Only browser presentation APIs are shimmed: no chess state or moves are mocked.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {Worker as NodeWorker} from "node:worker_threads";
import {WASI} from "node:wasi";
import {setTimeout as sleep} from "node:timers/promises";

const fileFetch = async url => new Response(readFileSync(new URL(url)));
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
    this.value=value; this.disabled=false; this.children=[]; this.handlers={};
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
  console.log("PASS: app.js + worker.js: Xanh giữ nước mở đầu máy, đi lại cặp nước, Đỏ/hai người/thi đấu");
} finally {await Promise.all([...workers].map(worker=>worker.terminate()));}
