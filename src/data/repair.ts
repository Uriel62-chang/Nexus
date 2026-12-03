import type { Doc } from './documentModel'

export interface RelationRepair {
  documents: Doc[]
  repairs: string[]
}

// Old versions kept the previous parent marker after an active node was moved,
// or left active children under a deleted parent. Those rows are invisible in
// the tree, so normalize them before validation and on startup.
export function stripOrphanedParent(doc: Doc): Doc {
  if (!('orphanedParentId' in doc)) return doc
  const copy = { ...doc }
  delete copy.orphanedParentId
  return copy
}
export function repairDocumentRelations(documents: Doc[]): RelationRepair {
  const byId = new Map(documents.map(doc => [doc.id, doc]))
  const repairs: string[] = []
  const repaired = documents.map(original => {
    let doc = original
    const title = typeof doc.title === 'string' && doc.title ? doc.title : '未命名'
    if (original.deletedAt) {
      if (doc.parentId && !byId.has(doc.parentId)) {
        repairs.push(`已清除回收站文档“${title}”的缺失父节点`)
        doc = { ...doc, parentId: null, orphanedParentId: doc.orphanedParentId ?? doc.parentId }
      }
      return doc
    }
    if (doc.orphanedParentId != null) {
      repairs.push(`已清除活跃文档“${title}”的旧父节点标记`)
      doc = { ...doc, orphanedParentId: null }
    }
    if (doc.parentId) {
      const parent = byId.get(doc.parentId)
      if (!parent) {
        repairs.push(`已将“${title}”提升到顶层：父节点不存在`)
        doc = { ...doc, parentId: null, orphanedParentId: null }
      } else if (parent.deletedAt) {
        repairs.push(`已将“${title}”提升到顶层：父节点已在回收站`)
        doc = { ...doc, parentId: null, orphanedParentId: null }
      }
    }
    return doc
  })
  return { documents: repaired, repairs }
}
