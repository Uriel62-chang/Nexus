import { createReactBlockSpec } from '@blocknote/react'
import katex from 'katex'
import 'katex/dist/katex.min.css'
const createFormula=createReactBlockSpec({type:'formula',propSchema:{latex:{default:''}},content:'none'},{
 render:({block,editor})=>{
  let html='',error=''
  try{html=katex.renderToString(block.props.latex,{displayMode:true,throwOnError:true,trust:false})}catch(e){error=e instanceof Error?e.message:String(e)}
  return <div className="formula-block" contentEditable={false}><label>LaTeX <input aria-label="公式 LaTeX" value={block.props.latex} onChange={e=>editor.updateBlock(block,{type:'formula',props:{latex:e.target.value}})} placeholder="例如 q=k\\cdot v"/></label>{error?<p role="alert">公式错误：{error}</p>:<div aria-label="公式预览" dangerouslySetInnerHTML={{__html:html}}/>}</div>
 },
 toExternalHTML:({block})=><pre>{`$$\n${block.props.latex}\n$$`}</pre>
})
export const formulaBlock=createFormula()
