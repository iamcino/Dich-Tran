const $=id=>document.getElementById(id);
$("withdraw").addEventListener("click",async()=>{
  const receipt=$("receipt").value.trim();
  if(!receipt){$("withdrawStatus").textContent="Hãy nhập mã biên nhận.";return;}
  $("withdraw").disabled=true;
  try{
    const res=await fetch("/api/v1/withdraw",{method:"POST",credentials:"omit",headers:{"Content-Type":"application/json"},body:JSON.stringify({receipt})});
    $("withdrawStatus").textContent=res.ok?"Đã xóa kỳ phổ của mã này, nếu có.":"Chưa xóa được, thử lại sau.";
    if(res.ok)$("receipt").value="";
  }catch{$("withdrawStatus").textContent="Chưa xóa được, thử lại sau.";}
  $("withdraw").disabled=false;
});
