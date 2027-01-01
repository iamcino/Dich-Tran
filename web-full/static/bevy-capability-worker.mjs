import {rendererClass} from './bevy-capability.mjs';
// No caller/game data is accepted. Only coarse local capability is returned.
async function probe(){
 if(navigator.gpu){try{
  const a=await navigator.gpu.requestAdapter({powerPreference:'low-power'}),i=a?.info;
  const cls=rendererClass([i?.vendor,i?.architecture,i?.device,i?.description].filter(Boolean).join(' '),i?.isFallbackAdapter);
  if(cls==='software')return {software:true};
  if(a&&i?.isFallbackAdapter===false&&cls==='hardware-hint')return {backend:'webgpu'};
 }catch{}}
 try{
  if(typeof OffscreenCanvas!=='function')return {};
  const gl=new OffscreenCanvas(1,1).getContext('webgl2',{alpha:true,powerPreference:'low-power',failIfMajorPerformanceCaveat:true});
  if(!gl)return {};
  const ext=gl.getExtension('WEBGL_debug_renderer_info'),cls=rendererClass(ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):'');
  // Release this probe context off main; the enclosing one-shot worker ends.
  gl.getExtension('WEBGL_lose_context')?.loseContext();
  return cls==='software'?{software:true}:cls==='hardware-hint'?{backend:'webgl2'}:{};
 }catch{return {};}
}
postMessage(await probe());
