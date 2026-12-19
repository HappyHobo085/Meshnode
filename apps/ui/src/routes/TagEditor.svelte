<script lang="ts">
  import { toUiError, type UiError } from "../lib/api";
  import Button from "../lib/design/Button.svelte";
  import Chip from "../lib/design/Chip.svelte";
  import Field from "../lib/design/Field.svelte";
  import Icon from "../lib/design/Icon.svelte";

  interface Props {
    tags: readonly string[];
    hue?: number | null;
    onsave: (next: string[]) => Promise<void>;
  }
  let { tags, hue = null, onsave }: Props = $props();

  const MAX_TAGS = 16;
  const MAX_TAG_BYTES = 32;
  const bytesOf = (s: string) => new TextEncoder().encode(s).length;

  const uid = $props.id();
  let pending: string[] | null = $state(null);
  const shown = $derived(pending ?? [...tags]);
  let newTag = $state("");
  let problem: string | null = $state(null);
  let failure: UiError | null = $state(null);

  async function save(next: string[]): Promise<boolean> {
    if (pending) return false;
    pending = next;
    failure = null;
    try {
      await onsave(next);
      return true;
    } catch (err) {
      failure = toUiError(err);
      return false;
    } finally {
      pending = null;
    }
  }

  async function addTag() {
    const t = newTag.trim();
    problem = null;
    if (!t) return;
    if (/[,\s]/.test(t)) {
      problem = "Use one word per tag, without commas";
      return;
    }
    if (bytesOf(t) > MAX_TAG_BYTES) {
      problem = `Keep a tag to ${MAX_TAG_BYTES} characters`;
      return;
    }
    if (shown.includes(t)) {
      newTag = "";
      return;
    }
    if (shown.length >= MAX_TAGS) {
      problem = `A device can have up to ${MAX_TAGS} tags`;
      return;
    }
    if (await save([...shown, t])) newTag = "";
  }

  function removeTag(t: string) {
    problem = null;
    void save(shown.filter((x) => x !== t));
  }
</script>

<div class="tags-field" aria-busy={pending !== null}>
  <span class="label" id="{uid}-tags">Tags</span>
  {#if shown.length > 0}
    <div class="tags wrap" role="list" aria-labelledby="{uid}-tags">
      {#each shown as t (t)}
        <span role="listitem"><Chip label={t} {hue} onremove={() => removeTag(t)} /></span>
      {/each}
    </div>
  {:else}
    <p class="none">No tags yet.</p>
  {/if}
  <div class="add-tag">
    <Field
      label="Add a tag"
      bind:value={newTag}
      autocomplete="off"
      autocapitalize="off"
      spellcheck={false}
      placeholder="e.g. office"
      error={problem}
      onkeydown={(e: KeyboardEvent) => {
        if (e.key === "Enter") {
          e.preventDefault();
          void addTag();
        }
      }}
    />
    <Button aria-label="Add tag" busy={pending !== null} onclick={() => void addTag()}>
      <Icon name="plus" size={16} />Add
    </Button>
  </div>
  {#if failure}
    <p class="error" role="alert">
      {failure.message}{#if failure.hint}<span class="hint">{failure.hint}</span>{/if}
    </p>
  {/if}
</div>

<style>
  .tags-field {
    display: grid;
    gap: var(--s-2);
  }
  .label {
    font-size: var(--fs-sm);
    font-weight: var(--fw-medium);
    color: var(--ink-2);
  }
  .none {
    font-size: var(--fs-sm);
    color: var(--ink-3);
  }
  .tags {
    gap: var(--s-2);
  }
  .add-tag {
    display: flex;
    align-items: flex-start;
    gap: var(--s-2);
  }
  .add-tag :global(.field) {
    flex: 1;
    min-width: 0;
  }
  .add-tag > :global(.btn) {
    margin-top: calc(var(--fs-sm) * 1.5 + var(--s-2));
  }
  .error {
    font-size: var(--fs-sm);
    color: var(--danger);
  }
  .hint {
    display: block;
    color: var(--ink-2);
  }
</style>
