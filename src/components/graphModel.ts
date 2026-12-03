import { isFolder, type Doc } from '../data/documentModel'
import { extractReferences } from '../data/references'
export type GraphEdge={source:string;target:string;count:number}
export type GraphGroup={id:string;title:string;count:number;internal:number}
export type GraphIndex={docs:Doc[];byId:Map<string,Doc>;out:Map<string,Set<string>>;incoming:Map<string,Set<string>>;edges:GraphEdge[];groups:GraphGroup[];groupEdges:GraphEdge[];groupFor:Map<string,string>}
export function buildGraphIndex(documents:Doc[]):GraphIndex{
 const active=documents.filter(d=>!d.deletedAt),allById=new Map(active.map(d=>[d.id,d])),docs=active.filter(d=>!isFolder(d)),byId=new Map(docs.map(d=>[d.id,d])),out=new Map<string,Set<string>>(),incoming=new Map<string,Set<string>>(),edges:GraphEdge[]=[]
 for(const d of docs){const targets=new Set((d.links??extractReferences(d.body)).filter(id=>byId.has(id)));out.set(d.id,targets);for(const id of targets){if(!incoming.has(id))incoming.set(id,new Set());incoming.get(id)!.add(d.id);edges.push({source:d.id,target:id,count:1})}}
 const groupFor=new Map<string,string>()
 for(const doc of docs){let id=doc.id;const chain:string[]=[],seen=new Set<string>();while(!groupFor.has(id)&&!seen.has(id)){seen.add(id);chain.push(id);const parent=allById.get(id)?.parentId;if(!parent||!allById.has(parent))break;id=parent}const root=groupFor.get(id)??id;for(const member of chain)groupFor.set(member,root)}
 const groupMap=new Map<string,GraphGroup>();for(const d of docs){const id=groupFor.get(d.id)!;let g=groupMap.get(id);if(!g){g={id,title:allById.get(id)?.title??'',count:0,internal:0};groupMap.set(id,g)}g.count++}
 const aggregate=new Map<string,GraphEdge>();for(const edge of edges){const source=groupFor.get(edge.source)!,target=groupFor.get(edge.target)!;if(source===target){groupMap.get(source)!.internal++;continue}const key=source+'\0'+target;const item=aggregate.get(key);if(item)item.count++;else aggregate.set(key,{source,target,count:1})}
 const groups=[...groupMap.values()].sort((a,b)=>b.count-a.count||a.title.localeCompare(b.title)||a.id.localeCompare(b.id));return {docs,byId,out,incoming,edges,groups,groupEdges:[...aggregate.values()],groupFor}
}
export function neighbors(index:GraphIndex,id:string){return new Set([...(index.out.get(id)??[]),...(index.incoming.get(id)??[])])}
export function localIds(index:GraphIndex,center:string|null,expanded:Set<string>){if(!center||!index.byId.has(center))return [];const result=new Set([center]);for(const id of [center,...expanded])for(const other of neighbors(index,id))result.add(other);return [...result]}
export function pageIds(ids:string[],page:number,size:number,anchor?:string|null){if(!anchor)return ids.slice(page*size,(page+1)*size);const rest=ids.filter(id=>id!==anchor);return [anchor,...rest.slice(page*(size-1),(page+1)*(size-1))]}
