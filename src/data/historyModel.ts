import type { Doc } from './documentModel'
export type HistoryReason='auto'|'manual'|'switch'|'close'|'before_restore'|'restore'
export interface HistoryMeta {id:string;documentId:string;revision:number;title:string;createdAt:string;reason:HistoryReason;sizeBytes:number}
export interface HistoryPreview {title:string;body:Doc['body'];text:string}
export interface HistoryRestoreResult {document:Doc;historyWarning:string|null}
