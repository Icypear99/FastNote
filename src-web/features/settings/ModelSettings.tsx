import {useEffect, useMemo, useState} from 'react';
import type {ReactNode} from 'react';
import {useMutation, useQuery, useQueryClient} from '@tanstack/react-query';
import {CheckCircle2, RefreshCw, Save, ShieldCheck, TestTube2} from 'lucide-react';
import {commands, isTauriRuntime} from '../../core/services/commands';
import type {AiProvider, ModelRole} from '../../shared/types';

const roleLabels: Record<ModelRole, string> = {
  chat: '对话',
  vision: '视觉',
  embedding: '嵌入向量',
  rerank: '重排',
};

const roleDescriptions: Record<ModelRole, string> = {
  chat: '普通对话和知识库问答默认使用的模型。',
  vision: '识别图片、图表和低文本密度文档。',
  embedding: '生成知识库语义检索向量。',
  rerank: '对关键词与向量召回结果重新排序。',
};

const providerTypeOptions: Array<{value: AiProvider['providerKind']; label: string}> = [
  {value: 'openai', label: 'OpenAI'},
  {value: 'deepseek', label: 'DeepSeek'},
  {value: 'glm', label: '智谱 GLM'},
  {value: 'siliconflow', label: 'SiliconFlow'},
  {value: 'minimax', label: 'MiniMax'},
  {value: 'custom', label: '自定义 OpenAI-compatible'},
];

export function ProviderSettingsPanel() {
  const queryClient = useQueryClient();
  const query = useQuery({queryKey: ['providers'], queryFn: commands.listProviders, enabled: isTauriRuntime()});
  const [selectedId, setSelectedId] = useState('');
  const [draft, setDraft] = useState<AiProvider>();
  const [apiKey, setApiKey] = useState('');
  const [message, setMessage] = useState('');
  const providers = query.data ?? [];
  const selected = providers.find((item) => item.id === selectedId) ?? providers[0];

  useEffect(() => {
    if (!selected) return;
    setSelectedId(selected.id);
    setDraft({...selected});
  }, [selected]);

  const refresh = () => queryClient.invalidateQueries({queryKey: ['providers']});
  const save = useMutation({
    mutationFn: async () => {
      if (!draft) throw new Error('请选择服务商');
      const provider = await commands.saveProvider(draft);
      if (apiKey.trim()) await commands.setProviderSecret(provider.id, apiKey);
      return provider;
    },
    onSuccess: async () => {
      setApiKey('');
      setMessage('服务商配置已保存');
      await refresh();
    },
    onError: (error) => setMessage(String(error)),
  });
  const sync = useMutation({
    mutationFn: () => commands.syncProviderModels(selected!.id),
    onSuccess: async (items) => {
      setMessage(`已同步 ${items.length} 个模型，可继续修正模型角色。`);
      await refresh();
    },
    onError: (error) => setMessage(String(error)),
  });
  const test = useMutation({
    mutationFn: () => commands.testProvider(selected!.id),
    onSuccess: (latency) => setMessage(`连接测试成功，耗时 ${latency} ms。`),
    onError: (error) => setMessage(String(error)),
  });

  if (!isTauriRuntime()) {
    return <SettingsNotice>服务商凭据仅桌面端可配置，API Key 会保存到 Windows Credential Manager。</SettingsNotice>;
  }
  if (!draft) return <SettingsNotice>正在读取服务商配置…</SettingsNotice>;

  return (
    <section className="settings-section-stack provider-settings-panel">
      {message && <SettingsNotice tone={message.includes('成功') || message.includes('同步') ? 'success' : 'neutral'}>{message}</SettingsNotice>}

      <section className="settings-card">
        <SettingsField label="服务商" description="选择要查看和编辑的 AI 服务商。">
          <select value={selected?.id ?? ''} onChange={(event) => setSelectedId(event.target.value)}>
            {providers.map((provider) => <option key={provider.id} value={provider.id}>{provider.name}</option>)}
          </select>
        </SettingsField>
        <SettingsField label="显示名称">
          <input value={draft.name} onChange={(event) => setDraft({...draft, name: event.target.value})} />
        </SettingsField>
        <SettingsField label="服务商类型" description="决定默认接口格式和模型能力识别规则。">
          <select value={draft.providerKind} onChange={(event) => setDraft({...draft, providerKind: event.target.value as AiProvider['providerKind']})}>
            {providerTypeOptions.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}
          </select>
        </SettingsField>
        <SettingsField label="Base URL" description="服务商 API 的基础地址。">
          <input value={draft.baseUrl} onChange={(event) => setDraft({...draft, baseUrl: event.target.value})} />
        </SettingsField>
      </section>

      <SettingsGroupLabel>接口路径</SettingsGroupLabel>
      <section className="settings-card">
        <SettingsField label="Chat 路径"><input value={draft.chatPath} onChange={(event) => setDraft({...draft, chatPath: event.target.value})} /></SettingsField>
        <SettingsField label="Embedding 路径"><input value={draft.embeddingPath} onChange={(event) => setDraft({...draft, embeddingPath: event.target.value})} /></SettingsField>
        <SettingsField label="Rerank 路径"><input value={draft.rerankPath} onChange={(event) => setDraft({...draft, rerankPath: event.target.value})} /></SettingsField>
        <SettingsField label="Models 路径"><input value={draft.modelsPath} onChange={(event) => setDraft({...draft, modelsPath: event.target.value})} /></SettingsField>
        <SettingsField label="自定义请求头" description="JSON 对象；日志和前端不会返回凭据明文。">
          <textarea rows={3} value={draft.customHeaders} onChange={(event) => setDraft({...draft, customHeaders: event.target.value})} />
        </SettingsField>
      </section>

      <SettingsGroupLabel>凭据与连接</SettingsGroupLabel>
      <section className="settings-card">
        <SettingsField label="API Key" description={draft.hasKey ? `已保存凭据 ${draft.keyPrefix}••••••，留空保持不变。` : '凭据将保存到 Windows Credential Manager。'}>
          <input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={draft.hasKey ? '留空保持不变' : '输入 API Key'} />
        </SettingsField>
        <SettingsField label="连接操作" description="保存配置后可测试连接并同步模型列表。">
          <span className="provider-settings-actions">
            <button className="provider-action-btn primary" type="button" onClick={() => save.mutate()} disabled={save.isPending}>
              <Save />保存
            </button>
            <button className="provider-action-btn" type="button" onClick={() => test.mutate()} disabled={test.isPending || !selected?.hasKey}>
              <TestTube2 />测试连接
            </button>
            <button className="provider-action-btn" type="button" onClick={() => sync.mutate()} disabled={sync.isPending || !selected?.hasKey}>
              <RefreshCw />同步模型
            </button>
          </span>
        </SettingsField>
      </section>

      {draft.models.length > 0 && (
        <section className="provider-model-settings">
          <SettingsGroupLabel>模型能力</SettingsGroupLabel>
          <section className="settings-card">
            {draft.models.map((model) => (
              <SettingsField key={model.id} label={model.displayName} description={model.modelId}>
                <select aria-label={`${model.displayName} 的模型能力`} value={model.modelRole} onChange={(event) => {
                  void (async () => {
                    try {
                      await commands.upsertProviderModel({...model, modelRole: event.target.value as ModelRole});
                      await refresh();
                    } catch (error) {
                      setMessage(String(error));
                    }
                  })();
                }}>
                  {(Object.keys(roleLabels) as ModelRole[]).map((role) => <option key={role} value={role}>{roleLabels[role]}</option>)}
                </select>
              </SettingsField>
            ))}
          </section>
        </section>
      )}
    </section>
  );
}

export function DefaultModelsPanel() {
  const queryClient = useQueryClient();
  const providersQuery = useQuery({queryKey: ['providers'], queryFn: commands.listProviders, enabled: isTauriRuntime()});
  const defaultsQuery = useQuery({queryKey: ['model-defaults'], queryFn: commands.getModelDefaults, enabled: isTauriRuntime()});
  const models = useMemo(
    () => (providersQuery.data ?? []).flatMap((provider) => provider.models.map((model) => ({...model, providerName: provider.name}))),
    [providersQuery.data],
  );
  const update = async (role: ModelRole, value: string) => {
    await commands.setModelDefault(role, value || undefined);
    await queryClient.invalidateQueries({queryKey: ['model-defaults']});
  };

  if (!isTauriRuntime()) return <SettingsNotice>默认模型仅桌面端可配置。</SettingsNotice>;

  return (
    <section className="settings-section-stack provider-settings-panel">
      <section className="settings-card">
        {(Object.keys(roleLabels) as ModelRole[]).map((role) => (
          <SettingsField key={role} label={`默认${roleLabels[role]}模型`} description={roleDescriptions[role]}>
            <select value={defaultsQuery.data?.[role] ?? ''} onChange={(event) => void update(role, event.target.value)}>
              <option value="">未配置</option>
              {models.filter((model) => model.modelRole === role && model.enabled).map((model) => (
                <option key={model.id} value={model.id}>{model.displayName} · {model.providerName}</option>
              ))}
            </select>
          </SettingsField>
        ))}
        <SettingsField label="凭据存储" description="数据库和前端不会保存或返回 API Key 明文。">
          <span className="provider-credential-status"><ShieldCheck />Windows Credential Manager</span>
        </SettingsField>
      </section>
    </section>
  );
}

function SettingsField({label, description, children}: {label: string; description?: string; children: ReactNode}) {
  return (
    <article className="setting-row settings-dialog-row provider-setting-row">
      <span>
        <strong>{label}</strong>
        {description && <small>{description}</small>}
      </span>
      {children}
    </article>
  );
}

function SettingsGroupLabel({children}: {children: ReactNode}) {
  return <h3 className="settings-group-label">{children}</h3>;
}

function SettingsNotice({children, tone = 'neutral'}: {children: ReactNode; tone?: 'neutral' | 'success'}) {
  return <section className={`settings-inline-message ${tone}`} role="status">{tone === 'success' && <CheckCircle2 />}{children}</section>;
}
