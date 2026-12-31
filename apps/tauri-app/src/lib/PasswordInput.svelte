<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    id,
    value = $bindable(""),
    placeholder = "",
    autocomplete = "off",
    required = false,
    minlength,
  }: {
    id: string;
    value: string;
    placeholder?: string;
    autocomplete?: "off" | "current-password" | "new-password";
    required?: boolean;
    minlength?: number;
  } = $props();

  let revealed = $state(false);
</script>

<div class="password-wrap">
  <input
    {id}
    class="input password-input"
    type={revealed ? "text" : "password"}
    {autocomplete}
    autocapitalize="none"
    autocorrect="off"
    spellcheck="false"
    {placeholder}
    {required}
    {minlength}
    bind:value
  />
  <button
    type="button"
    class="password-toggle"
    aria-label={revealed ? "Hide secret" : "Show secret"}
    title={revealed ? "Hide" : "Show"}
    onclick={() => (revealed = !revealed)}
  >
    <Icon name={revealed ? "eye-off" : "eye"} size={15} />
  </button>
</div>
