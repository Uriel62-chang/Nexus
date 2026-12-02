import { computeLayout, type LayoutEdge, type LayoutNode } from './graphLayout'
self.onmessage=(event:MessageEvent<{nodes:LayoutNode[];edges:LayoutEdge[];id:number}>)=>{const {nodes,edges,id}=event.data;self.postMessage({id,positions:computeLayout(nodes,edges)})}
