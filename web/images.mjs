const MAX_BYTES=2*1024*1024,MAX_PIXELS=4000000;
const ascii=(b,p,n)=>String.fromCharCode(...b.subarray(p,p+n));
const u16=(b,p)=>b[p]*256+b[p+1];
const le16=(b,p)=>b[p]+b[p+1]*256;
const le24=(b,p)=>b[p]+b[p+1]*256+b[p+2]*65536;
function dimensions(width,height){if(!width||!height||width>8192||height>8192||width*height>MAX_PIXELS)throw Error('Ảnh vượt giới hạn pixel');return {width,height};}
export function inspectImage(b){
  if(!(b instanceof Uint8Array)||b.length>MAX_BYTES||b.length<10)throw Error('Ảnh vượt giới hạn hoặc không hợp lệ');
  if(b[0]===255&&b[1]===216){let p=2;while(p+4<=b.length){if(b[p++]!==255)throw Error('JPEG lỗi');while(b[p]===255)p++;const marker=b[p++];if(marker===217||marker===218)break;if(marker===216||(marker>=208&&marker<=215))continue;const length=u16(b,p);if(length<2||p+length>b.length)throw Error('JPEG lỗi');if([192,193,194].includes(marker)){if(length<8||b[p+2]!==8)throw Error('JPEG không hỗ trợ');return {...dimensions(u16(b,p+5),u16(b,p+3)),type:'image/jpeg'};}p+=length;}throw Error('Không đọc được kích thước JPEG');}
  if(b.length>=24&&ascii(b,1,3)==='PNG'&&b[0]===137&&ascii(b,12,4)==='IHDR'){
    const v=new DataView(b.buffer,b.byteOffset,b.byteLength),result={...dimensions(v.getUint32(16),v.getUint32(20)),type:'image/png'};let p=8;
    while(p+12<=b.length){const len=v.getUint32(p);if(p+len+12>b.length)throw Error('PNG lỗi');if(ascii(b,p+4,4)==='acTL')throw Error('Không nhận ảnh động');p+=len+12;}if(p!==b.length)throw Error('PNG lỗi');return result;
  }
  if(b.length>=30&&ascii(b,0,4)==='RIFF'&&ascii(b,8,4)==='WEBP'){
    const v=new DataView(b.buffer,b.byteOffset,b.byteLength);let p=12,result;
    while(p+8<=b.length){const kind=ascii(b,p,4),len=v.getUint32(p+4,true),d=p+8;if(d+len>b.length)throw Error('WebP lỗi');if(kind==='ANIM'||kind==='ANMF')throw Error('Không nhận ảnh động');
      if(kind==='VP8X'&&len>=10){if(b[d]&2)throw Error('Không nhận ảnh động');result=dimensions(le24(b,d+4)+1,le24(b,d+7)+1);}
      if(kind==='VP8L'&&len>=5&&b[d]===47){const bits=v.getUint32(d+1,true);result=dimensions((bits&16383)+1,((bits>>>14)&16383)+1);}
      if(kind==='VP8 '&&len>=10&&b[d+3]===157&&b[d+4]===1&&b[d+5]===42)result=dimensions(le16(b,d+6)&16383,le16(b,d+8)&16383);
      p=d+len+(len%2);
    }
    if(result)return {...result,type:'image/webp'};
  }
  throw Error('Chỉ nhận JPEG, PNG hoặc WebP tĩnh');
}
export function validateJpeg(b){const d=inspectImage(b);if(d.type!=='image/jpeg'||d.width>1280||d.height>1280)throw Error('Ảnh E2EE chưa được chuẩn hóa an toàn');return d;}
export async function normalizeImage(file){
  if(file.size>MAX_BYTES)throw Error('Ảnh tối đa 2 MiB');const raw=new Uint8Array(await file.arrayBuffer()),info=inspectImage(raw);
  const bitmap=await createImageBitmap(new Blob([raw],{type:info.type}));
  try{dimensions(bitmap.width,bitmap.height);const scale=Math.min(1,1280/bitmap.width,1280/bitmap.height),width=Math.max(1,Math.round(bitmap.width*scale)),height=Math.max(1,Math.round(bitmap.height*scale));
    const canvas=typeof OffscreenCanvas==='function'?new OffscreenCanvas(width,height):Object.assign(document.createElement('canvas'),{width,height});canvas.getContext('2d').drawImage(bitmap,0,0,width,height);
    const blob=canvas.convertToBlob?await canvas.convertToBlob({type:'image/jpeg',quality:0.8}):await new Promise(resolve=>canvas.toBlob(resolve,'image/jpeg',0.8));
    if(!blob)throw Error('Không xử lý được ảnh');const jpeg=new Uint8Array(await blob.arrayBuffer());validateJpeg(jpeg);return jpeg;
  }finally{bitmap.close();}
}
