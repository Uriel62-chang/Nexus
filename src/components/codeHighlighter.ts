import { createBundledHighlighter } from 'shiki/core'
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript'

const createHighlighter=createBundledHighlighter({
 langs:{
  javascript:()=>import('@shikijs/langs/javascript'),
  typescript:()=>import('@shikijs/langs/typescript'),
  python:()=>import('@shikijs/langs/python'),
  java:()=>import('@shikijs/langs/java'),
  c:()=>import('@shikijs/langs/c'),
  cpp:()=>import('@shikijs/langs/cpp'),
  csharp:()=>import('@shikijs/langs/csharp'),
  sql:()=>import('@shikijs/langs/sql'),
  html:()=>import('@shikijs/langs/html'),
  css:()=>import('@shikijs/langs/css'),
  json:()=>import('@shikijs/langs/json'),
  bash:()=>import('@shikijs/langs/bash'),
  markdown:()=>import('@shikijs/langs/markdown'),
  rust:()=>import('@shikijs/langs/rust'),
  go:()=>import('@shikijs/langs/go'),
  xml:()=>import('@shikijs/langs/xml'),
  yaml:()=>import('@shikijs/langs/yaml'),
  mermaid:()=>import('@shikijs/langs/mermaid')
 },
 themes:{'github-light':()=>import('@shikijs/themes/github-light'),'github-dark':()=>import('@shikijs/themes/github-dark')},
 engine:()=>createJavaScriptRegexEngine()
})
export const createCodeHighlighter=()=>createHighlighter({themes:['github-light','github-dark'],langs:[]})
