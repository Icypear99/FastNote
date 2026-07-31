# CSS architecture

FastNote styles follow ownership boundaries instead of collecting page rules in
one global file.

## Layers

1. `base.css` owns design tokens, theme values, and element defaults.
2. `layout.css` owns the application shell, title bar, navigation, and viewport
   regions.
3. `components.css` owns primitives that are used by multiple features.
4. `features.css` is an import manifest. It must not contain selectors.
5. `features/<name>/<name>.css` owns one product area's selectors.

`workspace.css` is the intentional exception for the task and essay workspace
shell they currently share.

## Rules

- Put new feature styles beside the feature that renders the class.
- Prefix feature classes with the feature name, such as `task-`, `essay-`,
  `settings-`, or `knowledge-`.
- Keep responsive rules in the same feature file as the selector they modify.
- Shared styles must describe reusable UI or application layout, not a product
  feature. Promote a pattern to shared only after at least two features use it.
- Do not create selector groups that couple unrelated features. Extract a shared
  component or write separate feature rules.
- Prefer Astryx component props. When custom CSS is required, use existing
  design tokens instead of raw values for new declarations.
- Preserve the order in `features.css`; moving an import is a cascade change and
  requires visual regression checks.
- Do not recreate `pages.css` or add selectors directly to `features.css`.
