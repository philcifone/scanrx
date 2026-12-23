<!-- RX-UI: the close mark, the same as photoRx's. -->
<!--
  The close mark: Lucide's X, drawn as one path. Lucide draws it as two
  strokes, each antialiased on its own, and where they cross their soft
  edges add up to a seam; one path is filled as one shape.
  Takes Lucide's size and strokeWidth, so it swaps in for X.
-->
<script lang="ts">
  let { size = 24, strokeWidth = 2 }: { size?: number; strokeWidth?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width={strokeWidth}
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12" /></svg>
