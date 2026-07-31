import {useEffect, useMemo, useState} from 'react';
import {useMutation, useQuery, useQueryClient} from '@tanstack/react-query';
import {Banner} from '@astryxdesign/core/Banner';
import {Button} from '@astryxdesign/core/Button';
import {ChatComposer, ChatMessage, ChatMessageBubble} from '@astryxdesign/core/Chat';
import {CheckboxInput} from '@astryxdesign/core/CheckboxInput';
import {HStack} from '@astryxdesign/core/HStack';
import {Layout, LayoutContent, LayoutPanel} from '@astryxdesign/core/Layout';
import {List, ListItem} from '@astryxdesign/core/List';
import {Selector} from '@astryxdesign/core/Selector';
import {StatusDot} from '@astryxdesign/core/StatusDot';
import {TextInput} from '@astryxdesign/core/TextInput';
import {VStack} from '@astryxdesign/core/VStack';
import {Database, FilePlus2, FolderPlus, RefreshCw, RotateCcw, Search, XCircle} from 'lucide-react';
import {commands, isTauriRuntime} from '../../core/services/commands';
import type {Citation, KnowledgeChatEvent, KnowledgeDocument, KnowledgeJob, SearchHit} from '../../shared/types';
import {useKnowledgeStore} from './knowledgeStore';

type ChatEntry = {id: string; role: 'user' | 'assistant'; content: string; citations?: Citation[]};

export default function KnowledgePage() {
  const queryClient = useQueryClient();
  const {currentKnowledgeBaseId, selectedDocumentIds, activeConversationId, setCurrentKnowledgeBaseId, toggleDocument, setActiveConversationId} = useKnowledgeStore();
  const [newName, setNewName] = useState('');
  const [searchText, setSearchText] = useState('');
  const [searchResults, setSearchResults] = useState<SearchHit[]>([]);
  const [messages, setMessages] = useState<ChatEntry[]>([]);
  const [isStreaming, setIsStreaming] = useState(false);
  const [chatModelId, setChatModelId] = useState('');
  const [previewCitation, setPreviewCitation] = useState<Citation>();
  const [error, setError] = useState('');

  const basesQuery = useQuery({queryKey: ['knowledge-bases'], queryFn: commands.listKnowledgeBases, enabled: isTauriRuntime()});
  const providersQuery = useQuery({queryKey: ['providers'], queryFn: commands.listProviders, enabled: isTauriRuntime()});
  const documentsQuery = useQuery({queryKey: ['knowledge-documents', currentKnowledgeBaseId], queryFn: () => commands.listKnowledgeDocuments(currentKnowledgeBaseId!), enabled: Boolean(currentKnowledgeBaseId) && isTauriRuntime(), refetchInterval: 3_000});
  const jobsQuery = useQuery({queryKey: ['knowledge-jobs', currentKnowledgeBaseId], queryFn: () => commands.listKnowledgeJobs(currentKnowledgeBaseId!), enabled: Boolean(currentKnowledgeBaseId) && isTauriRuntime(), refetchInterval: 2_000});

  const bases = basesQuery.data ?? [];
  const currentBase = bases.find((item) => item.id === currentKnowledgeBaseId);
  const models = (providersQuery.data ?? []).flatMap((provider) => provider.models.filter((model) => model.enabled));
  const roleOptions = (role: 'chat' | 'embedding' | 'rerank') => models.filter((model) => model.modelRole === role).map((model) => ({value: model.id, label: `${model.displayName} · ${(providersQuery.data ?? []).find((provider) => provider.id === model.providerId)?.name ?? ''}`}));

  useEffect(() => {
    if (!currentKnowledgeBaseId && bases[0]) setCurrentKnowledgeBaseId(bases[0].id);
  }, [bases, currentKnowledgeBaseId, setCurrentKnowledgeBaseId]);

  const invalidate = async () => {
    await Promise.all([
      queryClient.invalidateQueries({queryKey: ['knowledge-bases']}),
      queryClient.invalidateQueries({queryKey: ['knowledge-documents', currentKnowledgeBaseId]}),
      queryClient.invalidateQueries({queryKey: ['knowledge-jobs', currentKnowledgeBaseId]}),
    ]);
  };

  const createBase = useMutation({mutationFn: () => commands.createKnowledgeBase({name: newName.trim()}), onSuccess: async (value) => {setNewName(''); setCurrentKnowledgeBaseId(value.id); await invalidate();}, onError: showError});
  const updateBase = useMutation({mutationFn: commands.updateKnowledgeBase, onSuccess: invalidate, onError: showError});
  const runImport = async (action: Promise<number>) => {try {setError(''); await action; await invalidate();} catch (reason) {showError(reason);}};

  function showError(reason: unknown) {setError(reason instanceof Error ? reason.message : String(reason));}

  const updateCurrentBase = (patch: Record<string, unknown>) => {
    if (!currentBase) return;
    updateBase.mutate({
      id: currentBase.id,
      name: currentBase.name,
      description: currentBase.description,
      embeddingModelId: currentBase.embeddingModelId,
      rerankModelId: currentBase.rerankModelId,
      chunkSize: currentBase.chunkSize,
      chunkOverlap: currentBase.chunkOverlap,
      retrievalTopK: currentBase.retrievalTopK,
      remoteProcessingAccepted: currentBase.remoteProcessingAccepted,
      ...patch,
    });
  };

  const performSearch = async () => {
    if (!currentKnowledgeBaseId || !searchText.trim()) return;
    try {setSearchResults(await commands.searchKnowledge(currentKnowledgeBaseId, searchText, selectedDocumentIds)); setError('');} catch (reason) {showError(reason);}
  };

  const sendMessage = async (content: string) => {
    if (!currentKnowledgeBaseId || !content.trim() || isStreaming) return;
    const userId = crypto.randomUUID();
    setMessages((items) => [...items, {id: userId, role: 'user', content}, {id: 'streaming', role: 'assistant', content: ''}]);
    setIsStreaming(true);
    try {
      await commands.sendKnowledgeMessage({knowledgeBaseId: currentKnowledgeBaseId, content, conversationId: activeConversationId, documentIds: selectedDocumentIds, chatModelId: chatModelId || undefined}, handleChatEvent);
    } catch (reason) {showError(reason);} finally {setIsStreaming(false);}
  };

  const handleChatEvent = (event: KnowledgeChatEvent) => {
    if (event.type === 'started') {setActiveConversationId(event.conversationId); setMessages((items) => items.map((item) => item.id === 'streaming' ? {...item, id: event.messageId} : item));}
    if (event.type === 'token') setMessages((items) => items.map((item, index) => index === items.length - 1 && item.role === 'assistant' ? {...item, content: item.content + event.content} : item));
    if (event.type === 'citations') setMessages((items) => items.map((item, index) => index === items.length - 1 && item.role === 'assistant' ? {...item, citations: event.items} : item));
    if (event.type === 'error') setError(event.message);
  };

  if (!isTauriRuntime()) return <Banner status="info" title="本地知识库仅桌面端可用" description="文件系统、SQLite FTS5 和 sqlite-vec 索引不会在浏览器预览模式中模拟。" container="section" />;

  return (
    <Layout height="fill"
      start={<LayoutPanel label="知识库" hasDivider><VStack width={248} height="100%" padding={3} gap={3}>
        <HStack gap={2}><TextInput label="新知识库名称" isLabelHidden value={newName} placeholder="新知识库" onChange={setNewName} /><Button label="创建知识库" isIconOnly icon={<Database />} onClick={() => createBase.mutate()} isDisabled={!newName.trim()} /></HStack>
        <List density="compact" hasDividers header={<strong>知识库</strong>}>
          {bases.map((base) => <ListItem key={base.id} label={base.name} description={`${base.documentCount} 个文档 · ${base.pendingJobCount} 个任务`} isSelected={base.id === currentKnowledgeBaseId} onClick={() => setCurrentKnowledgeBaseId(base.id)} />)}
        </List>
        {currentBase && <VStack gap={2}>
          <Selector label="Embedding 模型" size="sm" value={currentBase.embeddingModelId ?? ''} placeholder="使用全局默认" options={roleOptions('embedding')} onChange={(value) => updateCurrentBase({embeddingModelId: value || null})} />
          <Selector label="Rerank 模型" size="sm" value={currentBase.rerankModelId ?? ''} placeholder="使用全局默认" options={roleOptions('rerank')} onChange={(value) => updateCurrentBase({rerankModelId: value || null})} />
          <CheckboxInput label="允许远程处理文档片段" description="Embedding、视觉和重排会向所选服务商发送片段。" size="sm" value={currentBase.remoteProcessingAccepted} onChange={(value) => updateCurrentBase({remoteProcessingAccepted: value})} />
        </VStack>}
      </VStack></LayoutPanel>}
      content={<LayoutContent label="文档与索引任务"><VStack height="100%" padding={3} gap={3}>
        {error && <Banner status="error" title="操作失败" description={error} />}
        <HStack gap={2} vAlign="end">
          <Button label="添加文件" icon={<FilePlus2 />} size="sm" onClick={() => currentKnowledgeBaseId && void runImport(commands.addKnowledgeFiles(currentKnowledgeBaseId))} isDisabled={!currentKnowledgeBaseId} />
          <Button label="添加目录" icon={<FolderPlus />} size="sm" onClick={() => currentKnowledgeBaseId && void runImport(commands.addKnowledgeDirectory(currentKnowledgeBaseId))} isDisabled={!currentKnowledgeBaseId} />
          <Button label="重新扫描" icon={<RefreshCw />} size="sm" variant="ghost" onClick={() => currentKnowledgeBaseId && void runImport(commands.rescanKnowledgeBase(currentKnowledgeBaseId))} isDisabled={!currentKnowledgeBaseId} />
        </HStack>
        {previewCitation && <Banner status="info" title={`${previewCitation.documentName}${citationLocation(previewCitation)}`} description={previewCitation.quote} isDismissable onDismiss={() => setPreviewCitation(undefined)} />}
        <HStack gap={2} vAlign="end"><TextInput label="在当前知识库搜索" value={searchText} onChange={setSearchText} placeholder="关键词或语义问题" /><Button label="搜索" isIconOnly icon={<Search />} onClick={() => void performSearch()} /></HStack>
        {searchResults.length > 0 && <List density="compact" hasDividers header={<strong>检索结果</strong>}>{searchResults.map((hit) => <ListItem key={hit.chunkId} label={hit.documentName} description={hit.content} endContent={<small>{hit.rerankScore?.toFixed(3) ?? hit.score.toFixed(3)}</small>} />)}</List>}
        <List density="compact" hasDividers header={<strong>文档</strong>}>
          {(documentsQuery.data ?? []).map((document) => <DocumentRow key={document.id} document={document} selected={selectedDocumentIds.includes(document.id)} onToggle={() => toggleDocument(document.id)} />)}
        </List>
        <List density="compact" hasDividers header={<strong>索引任务</strong>}>
          {(jobsQuery.data ?? []).map((job) => <JobRow key={job.id} job={job} onRetry={async () => {await commands.retryKnowledgeJob(job.id); await invalidate();}} onCancel={async () => {await commands.cancelKnowledgeJob(job.id); await invalidate();}} />)}
        </List>
      </VStack></LayoutContent>}
      end={<LayoutPanel label="文档对话" hasDivider><VStack width={360} height="100%" padding={3} gap={3}>
        <header><strong>文档对话</strong><p>{selectedDocumentIds.length ? `限定 ${selectedDocumentIds.length} 个文件` : '使用当前知识库全部已索引文档'}</p></header>
        <VStack gap={3} isScrollable height="100%">
          {messages.map((message) => <ChatMessage key={message.id} sender={message.role}><ChatMessageBubble variant={message.role === 'assistant' ? 'ghost' : 'filled'}>{message.content || '正在生成...'}{message.citations?.length ? <HStack gap={1} wrap="wrap">{message.citations.map((citation) => <Button key={citation.id} label={`${citation.sourceLabel} ${citation.documentName}`} size="sm" variant="ghost" onClick={() => setPreviewCitation(citation)} />)}</HStack> : null}</ChatMessageBubble></ChatMessage>)}
        </VStack>
        <ChatComposer onSubmit={(value) => void sendMessage(value)} isStopShown={isStreaming} isDisabled={!currentKnowledgeBaseId} placeholder="询问当前知识库" footerActions={<Selector label="对话模型" isLabelHidden size="sm" value={chatModelId} placeholder="默认对话模型" options={roleOptions('chat')} onChange={setChatModelId} />} />
      </VStack></LayoutPanel>}
    />
  );
}

function DocumentRow({document, selected, onToggle}: {document: KnowledgeDocument; selected: boolean; onToggle: () => void}) {
  const status = statusMeta(document.status);
  return <ListItem label={document.displayName} description={document.indexError || `${formatBytes(document.sizeBytes)} · ${status.label}`} startContent={<StatusDot variant={status.variant} label={status.label} isPulsing={document.status === 'pending'} />} endContent={<CheckboxInput label={`选择 ${document.displayName}`} isLabelHidden size="sm" value={selected} onChange={onToggle} isDisabled={document.status !== 'indexed'} />} />;
}

function JobRow({job, onRetry, onCancel}: {job: KnowledgeJob; onRetry: () => Promise<void>; onCancel: () => Promise<void>}) {
  const status = statusMeta(job.status);
  const actions = job.status === 'failed' || job.status === 'cancelled' ? <Button label="重试" isIconOnly icon={<RotateCcw />} size="sm" variant="ghost" clickAction={onRetry} /> : job.status === 'pending' || job.status === 'processing' ? <Button label="取消" isIconOnly icon={<XCircle />} size="sm" variant="ghost" clickAction={onCancel} /> : undefined;
  return <ListItem label={job.documentName} description={job.errorMessage || `${status.label} · ${job.progress}% · 尝试 ${job.attempts} 次`} startContent={<StatusDot variant={status.variant} label={status.label} isPulsing={job.status === 'processing'} />} endContent={actions} />;
}

function statusMeta(status: string): {label: string; variant: 'success' | 'warning' | 'error' | 'accent' | 'neutral'} {
  if (status === 'indexed' || status === 'completed') return {label: '已完成', variant: 'success'};
  if (status === 'failed' || status === 'missing') return {label: status === 'missing' ? '文件丢失' : '失败', variant: 'error'};
  if (status === 'processing') return {label: '处理中', variant: 'accent'};
  if (status === 'cancelled' || status === 'archived') return {label: status === 'cancelled' ? '已取消' : '已归档', variant: 'neutral'};
  return {label: '等待处理', variant: 'warning'};
}

function formatBytes(value: number) {if (value < 1024 * 1024) return `${Math.max(1, Math.round(value / 1024))} KB`; return `${(value / 1024 / 1024).toFixed(1)} MB`;}
function citationLocation(citation: Citation) {if (citation.pageNumber) return ` · 第 ${citation.pageNumber} 页`; if (citation.slideNumber) return ` · 第 ${citation.slideNumber} 张`; return '';}
