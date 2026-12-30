// Keep startup failures visible; never consume a new host link automatically.
try{
  const {dispatch}=await import('./bridge.mjs');
  Object.defineProperty(globalThis,'lowkyeBridge',{value:Object.freeze({dispatch}),configurable:false,writable:false});
  const {default:init}=await import('./ui.js');
  await init();
}catch(error){
  const startup=document.getElementById('startup');
  if(startup){startup.setAttribute('role','alert');startup.textContent=error?.name==='SecurityError'?'Trình duyệt đang chặn bộ nhớ phiên. Dùng tab thường trong trình duyệt đã ghép.':'Chưa mở được giao diện. Kiểm tra kết nối và quyền JavaScript/WebAssembly rồi tải lại trang.';}
}
