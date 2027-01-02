import assert from 'node:assert/strict';
import {packProjection,sceneKey} from './static/bevy-board.mjs';
const cells=Array(90).fill(0),back=[5,4,3,2,1,2,3,4,5];
for(const [side,r0,r1,r2] of [[-1,0,2,3],[1,9,7,6]]){
 back.forEach((v,f)=>cells[r0*9+f]=side*v);
 for(const f of [1,7])cells[r1*9+f]=side*6;
 for(const f of [0,2,4,6,8])cells[r2*9+f]=side*7;
}
let board=cells.slice(),capture=[0,0],selection=70;
const e={dt_cell:i=>board[i],dt_capture_count:i=>capture[i],dt_selected:()=>selection,dt_history_at:()=>70*128+7};
const options={e,covered:false,w:390,h:414,compact:true,flipped:false,prefs:{day:false,board:0,piece:0},focus:-1,motion:-1};
const start={board:board.slice(),legal:['h2h9'],history:[],ply:0,turn:'red'};
const a=packProjection({...options,snapshot:start});
assert.equal(a.length,230);assert.equal(a[18+90+7],2);assert.equal(a[18+70],6);
const b=packProjection({...options,snapshot:start,motion:100});
assert.equal(sceneKey(a),sceneKey(b));
assert.equal(packProjection({...options,snapshot:{...start,board:cells.map((x,i)=>i===70?8:x)}}),null);
board[7]=board[70];board[70]=0;capture=[1,0];selection=-1;
const c=packProjection({...options,snapshot:{board:board.slice(),legal:[],history:['h2h9'],ply:1,turn:'black'}});
assert.equal(c[198],-4);assert.equal(c[15],1);
assert.equal(packProjection({...options,snapshot:{board:board.slice(),legal:[],history:['h2h1'],ply:1,turn:'black'}}),null);
board=Array(90).fill(0);board[7]=8;board[89]=-1;capture=[1,0];
const hidden={board:board.slice(),legal:[],plies:[{captured:{was_dark:true,piece:-5},revealed:true}],ply:1,turn:'black',private_bag:['NEVER PROJECT']};
const d=packProjection({...options,covered:true,snapshot:hidden});
assert.equal(d[198],-8);assert(!Array.from(d.subarray(198)).includes(-5));assert.equal(d[14],1);
assert.equal(packProjection({...options,covered:true,snapshot:{...hidden,plies:[{captured:{was_dark:false,piece:-9}}]}}),null);
console.log('Bevy projection passed: geometry contract, actual capture replay, invalid state rejected, no hidden capture identity, motion key stable.');
