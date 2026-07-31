import {create} from 'zustand';

interface KnowledgeUiState {
  currentKnowledgeBaseId?: string;
  selectedDocumentIds: string[];
  activeConversationId?: string;
  setCurrentKnowledgeBaseId: (id?: string) => void;
  toggleDocument: (id: string) => void;
  clearDocuments: () => void;
  setActiveConversationId: (id?: string) => void;
}

export const useKnowledgeStore = create<KnowledgeUiState>((set) => ({
  selectedDocumentIds: [],
  setCurrentKnowledgeBaseId: (currentKnowledgeBaseId) => set({currentKnowledgeBaseId, selectedDocumentIds: [], activeConversationId: undefined}),
  toggleDocument: (id) => set((state) => ({selectedDocumentIds: state.selectedDocumentIds.includes(id) ? state.selectedDocumentIds.filter((item) => item !== id) : [...state.selectedDocumentIds, id]})),
  clearDocuments: () => set({selectedDocumentIds: []}),
  setActiveConversationId: (activeConversationId) => set({activeConversationId}),
}));
