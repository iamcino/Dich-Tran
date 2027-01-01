// Capability is local-only and ephemeral: no renderer identity is stored,
// transmitted, or used as a fingerprint. Known CPU adapters cannot safely
// initialize optional 3D while the authoritative raster is playable.
const SOFTWARE_RENDERER=/swiftshader|llvmpipe|lavapipe|softpipe|software|microsoft basic render driver|\bwarp\b|gdi generic|osmesa/i;
export function rendererClass(text,fallback=null){
 if(fallback===true||SOFTWARE_RENDERER.test(String(text||'')))return 'software';
 const hint=typeof text==='string'?text.trim():'';
 // Explicit positive hardware family hint; unrecognized/virtual strings
 // stay conservative rather than treating a nonempty label as proof.
 return /\b(?:nvidia|geforce|radeon|amd|ati|intel|iris|adreno|qualcomm|mali|arm|apple|powervr|imagination|samsung|xclipse|vivante|broadcom|videocore)\b/i.test(hint)?'hardware-hint':'unknown';
}
