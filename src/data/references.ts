export function extractReferences(value:unknown):string[]{
 const found=new Set<string>()
 function walk(node:unknown){if(Array.isArray(node)){for(const item of node)walk(item);return}if(!node||typeof node!=='object')return;const x=node as Record<string,unknown>;if(x.type==='docRef'&&x.props&&typeof x.props==='object'){const id=(x.props as Record<string,unknown>).targetId;if(typeof id==='string'&&id)found.add(id)}for(const v of Object.values(x))walk(v)}
 walk(value);return [...found]
}

export function validateReferenceNodes(value:unknown):void {
 const stack:{value:unknown;depth:number}[]=[{value,depth:0}];const uuid=/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
 while(stack.length){const node=stack.pop()!;if(node.depth>150)throw Error('正文嵌套过深');if(Array.isArray(node.value)){for(const value of node.value)stack.push({value,depth:node.depth+1});continue}if(!node.value||typeof node.value!=='object')continue;const x=node.value as Record<string,unknown>;if(x.type==='docRef'){const p=x.props as Record<string,unknown>|undefined;if(!p||typeof p.targetId!=='string'||!uuid.test(p.targetId)||typeof p.label!=='string')throw Error('文档引用格式无效')}if(x.type==='formula'||x.type==='inlineMath'){const p=x.props as Record<string,unknown>|undefined;if(!p||typeof p.latex!=='string')throw Error('公式格式无效')}for(const value of Object.values(x))stack.push({value,depth:node.depth+1})}
}
