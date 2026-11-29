export async function localImageData(file:File):Promise<string>{
 const accepted=['image/png','image/jpeg','image/webp','image/gif']
 if(!accepted.includes(file.type)||file.size>5*1024*1024)throw Error('图片仅支持不超过 5 MiB 的 PNG、JPEG、WebP 或 GIF。')
 const bytes=new Uint8Array(await file.slice(0,12).arrayBuffer());const ascii=(from:number,length:number)=>String.fromCharCode(...bytes.slice(from,from+length))
 const valid=file.type==='image/png'?bytes.length>=8&&[137,80,78,71,13,10,26,10].every((b,i)=>bytes[i]===b):file.type==='image/jpeg'?bytes.length>=3&&bytes[0]===255&&bytes[1]===216&&bytes[2]===255:file.type==='image/webp'?ascii(0,4)==='RIFF'&&ascii(8,4)==='WEBP':ascii(0,6)==='GIF87a'||ascii(0,6)==='GIF89a'
 if(!valid)throw Error('图片内容与文件类型不符。')
 return await new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(Error('读取图片失败，请重试。'));reader.readAsDataURL(file)})
}
