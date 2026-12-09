/**
 * Enforces that a locale catalog carries exactly the keys of the reference
 * catalog, at any depth. Values may differ per locale; keys may not.
 */
export type Catalog<T> = {
  [K in keyof T]: T[K] extends string ? string : Catalog<T[K]>;
};

type Join<K extends string, P extends string> = P extends "" ? K : `${K}.${P}`;

/**
 * Dotted paths to every string leaf of a namespace catalog. A label map whose
 * values are typed with this cannot hold a key that does not exist, so a typo
 * fails at compile time instead of surfacing as raw key text at runtime.
 */
export type LeafKeys<T> = T extends string
  ? ""
  : {
      [K in keyof T & string]: T[K] extends string
        ? K
        : Join<K, LeafKeys<T[K]>>;
    }[keyof T & string];
