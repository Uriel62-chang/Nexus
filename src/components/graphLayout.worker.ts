import { computeLayout, radialLayout, type LayoutEdge, type LayoutNode } from './graphLayout'
self.onmessage=(event:MessageEvent<{nodes:LayoutNode[];edges:LayoutEdge[];id:number;center?:string|null}>)=>{const {nodes,edges,id,center}=event.data;self.postMessage({id,positions:center?radialLayout(nodes,edges,center):computeLayout(nodes,edges)})}
