type Language = {name:string; aliases?:string[]}

/** Native-like searchable language chooser. The popup lives outside the editor. */
export function createLanguageMenu(languages:Record<string,Language>,current:string,isEnglish:boolean,onChange:(id:string)=>void){
 const button=document.createElement('button');button.type='button';button.className='nexus-code-language';button.setAttribute('aria-label','代码语言 / Code language');button.setAttribute('aria-haspopup','listbox');button.dataset.language=current
 const label=document.createElement('span');label.textContent=languages[current]?.name??current
 const arrow=document.createElement('span');arrow.className='nexus-code-language-arrow';arrow.setAttribute('aria-hidden','true');arrow.textContent='⌄';button.append(label,arrow)
 let popup:HTMLDivElement|undefined, active=0, matches:[string,Language][]=[]
 const close=(restore=false)=>{if(!popup)return;popup.remove();popup=undefined;document.removeEventListener('mousedown',outside,true);window.removeEventListener('resize',closeOnMove);window.removeEventListener('scroll',closeOnMove,true);if(restore && button.isConnected)button.focus()}
 const outside=(event:MouseEvent)=>{if(event.target instanceof Node && !popup?.contains(event.target) && !button.contains(event.target))close()}
 const closeOnMove=(event:Event)=>{if(event.target instanceof Node && popup?.contains(event.target))return;close()}
 const open=()=>{
  if(popup){close(true);return}
  popup=document.createElement('div');popup.className='nexus-language-popup';popup.dataset.theme=document.documentElement.dataset.theme??'light'
  const search=document.createElement('input');search.type='search';search.placeholder=isEnglish?'Search languages':'搜索语言';search.setAttribute('aria-label',isEnglish?'Search languages':'搜索语言');search.setAttribute('autocomplete','off')
  const list=document.createElement('div');list.className='nexus-language-list';list.setAttribute('role','listbox');list.setAttribute('aria-label',isEnglish?'Code languages':'代码语言')
  const empty=document.createElement('div');empty.className='nexus-language-empty';empty.textContent=isEnglish?'No languages found':'没有匹配的语言'
  popup.append(search,list,empty);document.body.append(popup)
  const rect=button.getBoundingClientRect(),width=220,height=290;popup.style.left=`${Math.max(8,Math.min(rect.right-width,window.innerWidth-width-8))}px`;popup.style.top=`${rect.bottom+height>window.innerHeight && rect.top>height?rect.top-height:rect.bottom+5}px`
  const choose=(id:string)=>{close();onChange(id)}
  const render=()=>{const query=search.value.trim().toLowerCase();matches=Object.entries(languages).filter(([id,lang])=>[id,lang.name,...(lang.aliases??[])].some(value=>value.toLowerCase().includes(query)));active=Math.min(active,Math.max(0,matches.length-1));list.replaceChildren();matches.forEach(([id,lang],index)=>{const item=document.createElement('button');item.type='button';item.setAttribute('role','option');item.setAttribute('aria-selected',String(id===current));item.dataset.id=id;item.className=index===active?'active':'';item.textContent=lang.name;item.addEventListener('click',()=>choose(id));list.append(item)});empty.hidden=matches.length>0}
  search.addEventListener('input',()=>{active=0;render()})
  search.addEventListener('keydown',event=>{event.stopPropagation();if(event.isComposing)return;if(event.key==='Escape'){event.preventDefault();close(true)}else if(event.key==='ArrowDown'||event.key==='ArrowUp'){event.preventDefault();if(matches.length){active=(active+(event.key==='ArrowDown'?1:-1)+matches.length)%matches.length;render();list.children[active]?.scrollIntoView({block:'nearest'})}}else if(event.key==='Enter'&&matches[active]){event.preventDefault();choose(matches[active][0])}})
  render();document.addEventListener('mousedown',outside,true);window.addEventListener('resize',closeOnMove);window.addEventListener('scroll',closeOnMove,true);search.focus()
 }
 button.addEventListener('click',open)
 return {button,destroy:()=>{close();button.removeEventListener('click',open)}}
}
