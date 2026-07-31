export type PanelKey = 'dashboard' | 'tasks' | 'essays' | 'knowledge' | 'tools' | 'assistant';
export type ThemeMode = 'system' | 'light' | 'dark' | 'deep-blue' | 'transparent';
export type AppLanguage = 'zh-CN' | 'en-US';
export type FontSizeMode = 'small' | 'default' | 'large';

export type TaskType = 'personal' | 'epic' | 'story' | 'task' | 'bug';
export type TaskPriority = 'P0' | 'P1' | 'P2' | 'P3';
export type TaskStatus = 'todo' | 'in_progress' | 'done';

export interface UserProfile {
  id: string;
  localUserKey: string;
  nickname: string;
  avatarUrl: string;
  phone: string;
  email: string;
  age: string;
  personality: string;
  gender: string;
  phoneBound: boolean;
  emailBound: boolean;
  loginProvider: 'local' | 'password' | 'phone' | 'email' | 'oauth';
  oauthProvider?: string;
  createdAt: string;
  updatedAt: string;
}

export interface Project {
  id: string;
  name: string;
  color: string;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
}

export interface Task {
  id: string;
  title: string;
  description: string;
  type: TaskType;
  priority: TaskPriority;
  status: TaskStatus;
  projectId?: string;
  labels: string[];
  dueDate: string;
  progress: number;
  parentId?: string;
  orderNum: number;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
}

export interface TaskPlacement {
  id: string;
  status: TaskStatus;
  dueDate: string;
  orderNum: number;
}

export interface EssayCategory {
  id: string;
  name: string;
  color: string;
  orderNum: number;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
}

export interface Essay {
  id: string;
  title: string;
  content: string;
  contentFormat: 'markdown' | 'tiptap-json';
  contentJson: string;
  summary: string;
  categoryId?: string;
  tags: string[];
  status: 'draft' | 'published';
  isPinned: boolean;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
  attachments: EssayAttachment[];
}

export interface EssayAttachment {
  id: string;
  noteId?: string;
  fileName: string;
  mimeType: string;
  sizeBytes: number;
  width: number;
  height: number;
  orderNum: number;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
  previewDataUrl: string;
}

export type EssayMutation = Partial<Essay> & {attachmentIds?: string[]};

export interface AiConversation {
  id: string;
  title: string;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
}

export interface AiMessage {
  id: string;
  conversationId: string;
  role: 'user' | 'assistant';
  content: string;
  createdAt: string;
}

export interface DashboardCard {
  id: string;
  cardType: string;
  cardConfig: Record<string, unknown>;
  isVisible: boolean;
  orderNum: number;
}

export interface Settings {
  aiProvider: 'mock' | 'openai-compatible';
  aiBaseUrl: string;
  aiModel: string;
  aiApiKey: string;
  themeMode: ThemeMode;
  language: AppLanguage;
  fontSize: FontSizeMode;
  workspacePath: string;
  sendMessageShortcut: string;
  globalSearchShortcut: string;
  newTaskShortcut: string;
  newEssayShortcut: string;
}

export interface WorkspaceSnapshot {
  profile: UserProfile;
  projects: Project[];
  tasks: Task[];
  essays: Essay[];
  essayCategories: EssayCategory[];
  conversations: AiConversation[];
  messages: AiMessage[];
  dashboardCards: DashboardCard[];
  settings: Settings;
}

export type ModelRole = 'chat' | 'vision' | 'embedding' | 'rerank';

export interface ProviderModel {
  id: string;
  providerId: string;
  modelId: string;
  displayName: string;
  modelRole: ModelRole;
  dimensions?: number;
  enabled: boolean;
  archivedAt?: string;
}

export interface AiProvider {
  id: string;
  name: string;
  providerKind: 'openai' | 'deepseek' | 'glm' | 'siliconflow' | 'minimax' | 'custom';
  baseUrl: string;
  chatPath: string;
  embeddingPath: string;
  rerankPath: string;
  modelsPath: string;
  customHeaders: string;
  keyPrefix: string;
  hasKey: boolean;
  enabled: boolean;
  models: ProviderModel[];
}

export interface ModelDefaults {
  chat?: string;
  vision?: string;
  embedding?: string;
  rerank?: string;
}

export interface KnowledgeBase {
  id: string;
  name: string;
  description: string;
  embeddingModelId?: string;
  rerankModelId?: string;
  chunkSize: number;
  chunkOverlap: number;
  retrievalTopK: number;
  remoteProcessingAccepted: boolean;
  activeGenerationId?: string;
  documentCount: number;
  pendingJobCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface KnowledgeDocument {
  id: string;
  knowledgeBaseId: string;
  sourceRootId: string;
  displayName: string;
  sourcePath: string;
  mimeType: string;
  sizeBytes: number;
  modifiedAt: string;
  contentHash: string;
  status: 'pending' | 'indexed' | 'failed' | 'missing' | 'archived';
  indexError?: string;
  activeVersionId?: string;
  createdAt: string;
  updatedAt: string;
}

export interface KnowledgeJob {
  id: string;
  knowledgeBaseId: string;
  documentId: string;
  documentName: string;
  jobType: string;
  status: 'pending' | 'processing' | 'completed' | 'failed' | 'cancelled';
  progress: number;
  attempts: number;
  errorMessage?: string;
  cancelRequested: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface SearchHit {
  chunkId: string;
  documentId: string;
  documentVersionId: string;
  documentName: string;
  content: string;
  headingPath: string;
  pageNumber?: number;
  slideNumber?: number;
  score: number;
  rerankScore?: number;
}

export interface Citation {
  id: string;
  messageId: string;
  citationIndex: number;
  documentId: string;
  documentVersionId: string;
  documentName: string;
  chunkId: string;
  sourceLabel: string;
  pageNumber?: number;
  slideNumber?: number;
  quote: string;
  score: number;
}

export type KnowledgeChatEvent =
  | {type: 'started'; conversationId: string; messageId: string}
  | {type: 'token'; content: string}
  | {type: 'citations'; items: Citation[]}
  | {type: 'finished'; conversationId: string; messageId: string}
  | {type: 'error'; message: string};
