export type LayoutNode={id:string;degree:number}
export type LayoutEdge={source:string;target:string;count:number}
export type LayoutPoint={id:string;x:number;y:number}
export function computeLayout(input:LayoutNode[],edges:LayoutEdge[]):LayoutPoint[]{
 const index=new Map(input.map((d,i)=>[d.id,i])),nodes=input.map((n,i)=>{const angle=i*2.399963,r=40+30*Math.sqrt(i);return {id:n.id,x:Math.cos(angle)*r,y:Math.sin(angle)*r}}),velocity=nodes.map(()=>({x:0,y:0}));for(let iteration=0;iteration<100;iteration++){const force=nodes.map(()=>({x:0,y:0}));for(let i=0;i<nodes.length;i++)for(let j=i+1;j<nodes.length;j++){let dx=nodes[i].x-nodes[j].x,dy=nodes[i].y-nodes[j].y;const d2=Math.max(100,dx*dx+dy*dy),d=Math.sqrt(d2),strength=Math.min(12,12000/d2);dx/=d;dy/=d;force[i].x+=dx*strength;force[i].y+=dy*strength;force[j].x-=dx*strength;force[j].y-=dy*strength}for(const edge of edges){const i=index.get(edge.source),j=index.get(edge.target);if(i===undefined||j===undefined||i===j)continue;const dx=nodes[j].x-nodes[i].x,dy=nodes[j].y-nodes[i].y,d=Math.hypot(dx,dy)||1,strength=(d-135)*.012;force[i].x+=dx/d*strength;force[i].y+=dy/d*strength;force[j].x-=dx/d*strength;force[j].y-=dy/d*strength}nodes.forEach((n,i)=>{velocity[i].x=(velocity[i].x+force[i].x-n.x*.0015)*.7;velocity[i].y=(velocity[i].y+force[i].y-n.y*.0015)*.7;n.x+=velocity[i].x;n.y+=velocity[i].y})}return nodes
}

/** Place shortest-path layers around the center in deterministic concentric rings. */
export function radialLayout(input:LayoutNode[],edges:LayoutEdge[],center:string):LayoutPoint[]{
 const ids=new Set(input.map(n=>n.id)),adj=new Map<string,Set<string>>();
 for(const id of ids)adj.set(id,new Set());
 for(const e of edges)if(ids.has(e.source)&&ids.has(e.target)){adj.get(e.source)!.add(e.target);adj.get(e.target)!.add(e.source)}
 const distances=new Map<string,number>([[center,0]]),queue=[center];
 for(let i=0;i<queue.length;i++)for(const next of adj.get(queue[i])??[])if(!distances.has(next)){distances.set(next,distances.get(queue[i])!+1);queue.push(next)}
 const rings=new Map<number,string[]>();for(const node of input){if(node.id===center)continue;const depth=distances.get(node.id)??Math.max(1,...distances.values())+1;const ring=rings.get(depth)??[];ring.push(node.id);rings.set(depth,ring)}
 const positions:LayoutPoint[]=[{id:center,x:0,y:0}];for(const [depth,ring] of rings){ring.sort();const radius=Math.max(depth*150,ring.length*30);ring.forEach((id,i)=>{const angle=-Math.PI/2+2*Math.PI*i/ring.length;positions.push({id,x:Math.cos(angle)*radius,y:Math.sin(angle)*radius})})}return positions
}

/** Group the current graph by real weakly connected components; no links are invented. */
export function clusterLayout(input:LayoutNode[],edges:LayoutEdge[]):LayoutPoint[]{
 const ids=new Set(input.map(n=>n.id)),adj=new Map(input.map(n=>[n.id,new Set<string>()]));for(const edge of edges)if(ids.has(edge.source)&&ids.has(edge.target)){adj.get(edge.source)!.add(edge.target);adj.get(edge.target)!.add(edge.source)}
 const seen=new Set<string>(),components:string[][]=[];for(const node of input){if(seen.has(node.id))continue;const group=[node.id];seen.add(node.id);for(let i=0;i<group.length;i++)for(const id of adj.get(group[i])??[])if(!seen.has(id)){seen.add(id);group.push(id)}components.push(group.sort())}components.sort((a,b)=>b.length-a.length||a[0].localeCompare(b[0]));
 const result:LayoutPoint[]=[];let cursor=0;for(const group of components){const radius=group.length===1?0:Math.max(90,group.length*24),centerX=cursor+radius,centerY=0;group.forEach((id,i)=>{const angle=-Math.PI/2+i*2*Math.PI/group.length;result.push({id,x:centerX+Math.cos(angle)*radius,y:centerY+Math.sin(angle)*radius})});cursor+=radius*2+100}const middle=cursor/2-50;return result.map(p=>({...p,x:p.x-middle}))
}
