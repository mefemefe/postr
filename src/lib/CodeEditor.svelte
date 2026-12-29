<script lang="ts">
  import { json } from "@codemirror/lang-json";
  import {
    HighlightStyle,
    ensureSyntaxTree,
    syntaxHighlighting,
    syntaxTree,
  } from "@codemirror/language";
  import { linter, lintGutter } from "@codemirror/lint";
  import { Compartment, EditorState, type Extension } from "@codemirror/state";
  import {
    EditorView,
    placeholder as placeholderExtension,
  } from "@codemirror/view";
  import { tags } from "@lezer/highlight";
  import { basicSetup } from "codemirror";
  import { onMount } from "svelte";

  let {
    value = $bindable(""),
    language,
    label,
    placeholder = "",
    onchange,
  }: {
    value: string;
    language: "json" | "text";
    label: string;
    placeholder?: string;
    onchange?: () => void;
  } = $props();

  let host = $state<HTMLDivElement | null>(null);
  let view: EditorView | undefined;
  let applyingExternalValue = false;
  const modeCompartment = new Compartment();

  // JSON token colors come from the app palette variables below, so the
  // editor follows the OS light/dark setting together with the rest of postr.
  const editorHighlightStyle = HighlightStyle.define([
    { tag: tags.propertyName, color: "var(--cm-property)" },
    { tag: tags.string, color: "var(--cm-string)" },
    { tag: tags.number, color: "var(--cm-number)" },
    { tag: [tags.bool, tags.null], color: "var(--cm-literal)" },
    { tag: tags.punctuation, color: "var(--cm-punctuation)" },
  ]);

  // An empty editor is a starting point, not invalid JSON to flag.
  // JSON.parse decides validity and supplies the message, but its error
  // position is not available in every webview, so locate the first parser
  // error in the syntax tree instead. Zero-width errors are widened to one
  // character so the diagnostic underline is visible.
  const jsonLinter = linter((view) => {
    const text = view.state.doc.toString();
    if (!text.trim()) return [];

    try {
      JSON.parse(text);
      return [];
    } catch (e) {
      if (!(e instanceof SyntaxError)) throw e;

      let from = 0;
      let to = 0;
      const tree =
        ensureSyntaxTree(view.state, text.length, 250) ?? syntaxTree(view.state);
      const cursor = tree.cursor();
      do {
        if (cursor.type.isError) {
          from = cursor.from;
          to = cursor.to;
          break;
        }
      } while (cursor.next());

      if (from === to) {
        if (to < text.length) to += 1;
        else from = Math.max(0, to - 1);
      }
      return [{ from, to, message: e.message, severity: "error" as const }];
    }
  });

  const editorTheme = EditorView.theme(
    {
      "&": {
        height: "100%",
        backgroundColor: "var(--panel)",
        color: "var(--text)",
        border: "1px solid var(--border)",
        borderRadius: "6px",
        overflow: "hidden",
      },
      "&.cm-focused": {
        outline: "2px solid var(--accent)",
        outlineOffset: "0",
      },
      ".cm-content": {
        fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
        fontSize: "0.85rem",
        lineHeight: "1.45",
        caretColor: "var(--accent)",
        padding: "0.55rem 0",
      },
      ".cm-gutters": {
        backgroundColor: "var(--panel)",
        color: "var(--muted)",
        borderRight: "1px solid var(--border)",
      },
      ".cm-activeLine": { backgroundColor: "var(--hover)" },
      ".cm-activeLineGutter": {
        backgroundColor: "var(--hover)",
        color: "var(--text)",
      },
      ".cm-placeholder": { color: "var(--muted)" },
      ".cm-selectionBackground": {
        backgroundColor:
          "color-mix(in srgb, var(--accent) 28%, transparent)",
      },
      ".cm-panels": {
        backgroundColor: "var(--panel)",
        color: "var(--text)",
      },
    },
    { dark: false },
  );

  function modeExtensions(): Extension[] {
    return [
      ...(language === "json" ? [json(), lintGutter(), jsonLinter] : []),
      EditorView.contentAttributes.of({
        "aria-label": label,
        spellcheck: "false",
      }),
      ...(placeholder ? [placeholderExtension(placeholder)] : []),
    ];
  }

  onMount(() => {
    if (!host) return;

    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup,
          syntaxHighlighting(editorHighlightStyle),
          modeCompartment.of(modeExtensions()),
          EditorView.lineWrapping,
          editorTheme,
          EditorView.updateListener.of((update) => {
            if (!update.docChanged || applyingExternalValue) return;
            value = update.state.doc.toString();
            onchange?.();
          }),
        ],
      }),
    });

    return () => {
      view?.destroy();
      view = undefined;
    };
  });

  // The parent sometimes replaces the whole value (loading a request,
  // switching bodies, or formatting JSON). Mirror that into CodeMirror
  // without reporting it back as another user edit.
  $effect(() => {
    const nextValue = value;
    if (!view) return;

    const currentValue = view.state.doc.toString();
    if (currentValue === nextValue) return;

    applyingExternalValue = true;
    try {
      view.dispatch({
        changes: { from: 0, to: currentValue.length, insert: nextValue },
      });
    } finally {
      applyingExternalValue = false;
    }
  });

  $effect(() => {
    const nextMode = modeExtensions();
    view?.dispatch({ effects: modeCompartment.reconfigure(nextMode) });
  });
</script>

<div bind:this={host} class="code-editor"></div>

<style>
  .code-editor {
    --cm-property: #6d28d9;
    --cm-string: #b91c1c;
    --cm-number: #1d4ed8;
    --cm-literal: #047857;
    --cm-punctuation: #52606d;

    flex: 1;
    min-height: 8rem;
  }

  @media (prefers-color-scheme: dark) {
    .code-editor {
      --cm-property: #c4b5fd;
      --cm-string: #fca5a5;
      --cm-number: #93c5fd;
      --cm-literal: #6ee7b7;
      --cm-punctuation: #9aa3ad;
    }
  }
</style>
