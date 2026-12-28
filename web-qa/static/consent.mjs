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
