import { SyntaxHighlightingExtension } from '@blocknote/core/extensions'

export const syntaxHighlighting = SyntaxHighlightingExtension({
  createHighlighter: async () => {
    const { createCodeHighlighter } = await import('./codeHighlighter')
    return createCodeHighlighter()
  }
})
