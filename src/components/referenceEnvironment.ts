import type { Doc } from '../data/documentModel'
type Environment={docs:Doc[];open:(id:string)=>void}
let environment:Environment={docs:[],open:()=>{}}
const listeners=new Set<()=>void>()
export function setReferenceEnvironment(docs:Doc[],open:(id:string)=>void){environment={docs,open};for(const listener of listeners)listener()}
export function subscribe(listener:()=>void){listeners.add(listener);return()=>listeners.delete(listener)}
export function getSnapshot(){return environment}
