import { BlockNoteSchema } from '@blocknote/core'
import { createReactInlineContentSpec } from '@blocknote/react'
import { formulaBlock } from './formula'
import { codeBlock } from './codeBlock'
import { inlineMath } from './inlineMath'
import { Reference } from './Reference'
const docReference=createReactInlineContentSpec({type:'docRef',propSchema:{targetId:{default:''},label:{default:''}},content:'none'}, {render:({inlineContent})=><Reference id={inlineContent.props.targetId} label={inlineContent.props.label}/>,toExternalHTML:({inlineContent})=><span>{inlineContent.props.label}</span>})
export const editorSchema=BlockNoteSchema.create().extend({inlineContentSpecs:{docRef:docReference,inlineMath},blockSpecs:{formula:formulaBlock,codeBlock}})
