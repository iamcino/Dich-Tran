// A receipt proves ownership of a single accepted contribution. HTTP 2xx alone
// is not proof: deduplication deliberately reveals no previous receipt.
export async function contributionResult(response,key){
 let status;
 try{status=(await response.json())?.status}catch{}
 if(response.ok&&(response.status===200||response.status===201)&&status==="accepted")
  return {done:true,receipt:key,message:"Đã gửi kỳ phổ. Mã biên nhận của bạn (chỉ hiện một lần, giữ để xóa khi muốn): "+key};
 if(response.status===200&&status==="already_exists")
  return {done:true,receipt:null,message:"Kỳ phổ đã có; không tạo đóng góp mới."};
 return {done:false,receipt:null,message:"Chưa gửi được kỳ phổ. Bạn vẫn chơi bình thường."};
}

// Declared provenance is intentional data, not proof of identity. Do not
// guess "human" from browser/UA or API transport.
const ACTORS=new Set(["human","agent","assisted"]);
export function declaredActors(mode,humanSide,red,black){
 if(mode==="local"&&ACTORS.has(red)&&ACTORS.has(black))return {red,black};
 if(mode==="machine"&&humanSide==="red"&&ACTORS.has(red))return {red,black:"native_engine"};
 if(mode==="machine"&&humanSide==="black"&&ACTORS.has(black))return {red:"native_engine",black};
 return null;
}
export function withConsentV2(payload,actors){
 if(!payload||!actors)throw Error("Chọn bên tham gia trước khi đóng góp");
 return {...payload,schema:"dt-public-game-v2",consent_version:"2026-12-v2",consent:true,actors};
}
