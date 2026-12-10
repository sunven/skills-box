import { memo, useMemo, type ReactElement, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import ReactMarkdown, { type Components } from "react-markdown";
import rehypeSanitize, { defaultSchema } from "rehype-sanitize";
import { openExternalUrl } from "../lib/api";
import { isHttpsUrl, safeMarkdownUrl, stripFrontmatter } from "../lib/markdown";
import {
  formatBytes,
  resolveSkillRelativePath,
} from "../lib/skill-content";
import { useSkillFileQuery } from "../hooks/use-skill-content";
import type { ScopeId } from "../lib/types";

const sanitizeSchema = {
  ...defaultSchema,
  protocols: {
    ...defaultSchema.protocols,
    href: ["https"],
    src: ["https"],
  },
};

export interface MarkdownFileLinks {
  /** Directory of the previewed markdown file, relative to the skill root. */
  baseDir: string;
  onNavigate: (path: string) => void;
}
export interface SkillInternalLinks extends MarkdownFileLinks {
  scope: ScopeId;
  skillId: string;
}

interface SafeLinkProps {
  href?: string;
  children?: ReactNode;
  onOpen: (url: string) => void;
  internalLinks?: MarkdownFileLinks;
}

function SafeLink({ href, children, onOpen, internalLinks }: SafeLinkProps) {
  if (typeof href !== "string" || href === "") {
    return <span className="text-muted-foreground">{children}</span>;
  }
  if (isHttpsUrl(href)) {
    return (
      <a
        href={href}
        rel="noreferrer noopener"
        className="text-primary underline underline-offset-2 hover:text-primary/80"
        onClick={(event) => {
          event.preventDefault();
          onOpen(href);
        }}
      >
        {children}
      </a>
    );
  }
  if (href.startsWith("#")) {
    return (
      <a
        href={href}
        className="text-primary underline underline-offset-2 hover:text-primary/80"
        onClick={(event) => {
          event.preventDefault();
          scrollToFragment(href);
        }}
      >
        {children}
      </a>
    );
  }
  const target = internalLinks
    ? resolveSkillRelativePath(internalLinks.baseDir, href)
    : null;
  if (!internalLinks || !target) {
    return <span className="text-muted-foreground">{children}</span>;
  }
  return (
    <a
      href={href}
      className="text-primary underline underline-offset-2 hover:text-primary/80"
      onClick={(event) => {
        event.preventDefault();
        internalLinks.onNavigate(target);
      }}
    >
      {children}
    </a>
  );
}

function scrollToFragment(href: string) {
  const raw = href.slice(1);
  if (!raw) return;
  let id = raw;
  try {
    id = decodeURIComponent(raw);
  } catch {
    return;
  }
  document.getElementById(id)?.scrollIntoView({ block: "start" });
}

function nodeText(node: ReactNode): string {
  if (typeof node === "string") return node;
  if (typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(nodeText).join("");
  if (node && typeof node === "object" && "props" in node) {
    return nodeText(
      (node as ReactElement<{ children?: ReactNode }>).props.children,
    );
  }
  return "";
}

function headingId(children: ReactNode): string {
  const text = nodeText(children).trim().toLowerCase();
  const slug = text
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .trim()
    .replace(/\s+/g, "-")
    .slice(0, 80);
  return slug || "section";
}

function MarkdownHeading2({ children }: { children?: ReactNode }) {
  return <h2 id={headingId(children)}>{children}</h2>;
}

function MarkdownHeading3({ children }: { children?: ReactNode }) {
  return <h3 id={headingId(children)}>{children}</h3>;
}

function MarkdownHeading4({ children }: { children?: ReactNode }) {
  return <h4 id={headingId(children)}>{children}</h4>;
}

function openExternal(url: string) {
  void openExternalUrl(url);
}

function ImageNote({
  label,
  note,
  onOpen,
}: {
  label: string;
  note: string;
  onOpen?: () => void;
}) {
  const { t } = useTranslation("detail");
  return (
    <span className="my-1 inline-flex flex-wrap items-center gap-1 rounded-sm border border-border bg-raised px-1.5 py-0.5 text-[12px] text-muted-foreground">
      <span>{t("content.image.label", { label })}</span>
      <span>{t("content.image.note", { note })}</span>
      {onOpen ? (
        <button
          type="button"
          className="text-primary underline underline-offset-2 hover:text-primary/80"
          onClick={onOpen}
        >
          {t("content.image.openFile")}
        </button>
      ) : null}
    </span>
  );
}

function InternalImage({
  src,
  alt,
  internalLinks,
}: {
  src: string;
  alt: string;
  internalLinks: SkillInternalLinks;
}) {
  const { t } = useTranslation("detail");
  const path = resolveSkillRelativePath(internalLinks.baseDir, src);
  const query = useSkillFileQuery(
    internalLinks.scope,
    internalLinks.skillId,
    path,
  );
  const label = alt || t("content.image.unnamed");
  if (!path) {
    return <ImageNote label={label} note={t("content.image.outsideSkill")} />;
  }
  if (query.isPending) {
    return <ImageNote label={label} note={t("content.image.loading")} />;
  }
  const data = query.data;
  if (data?.status === "ok" && data.dataUrl) {
    return (
      <span className="md-image-wrap">
        <img
          src={data.dataUrl}
          alt={label}
          className="md-image"
          data-testid="skill-markdown-image"
          draggable={false}
        />
        <button
          type="button"
          className="md-image-open"
          onClick={() => internalLinks.onNavigate(path)}
        >
          {t("content.image.openInContent")}
        </button>
      </span>
    );
  }
  const note =
    data?.status === "too_large"
      ? t("content.image.tooLarge", { limit: formatBytes(data.limitBytes) })
      : data?.status === "unreadable"
        ? t("content.image.unreadable")
        : t("content.image.localMissing");
  return (
    <ImageNote
      label={label}
      note={note}
      onOpen={() => internalLinks.onNavigate(path)}
    />
  );
}

interface SkillMarkdownProps {
  content: string;
  onOpenUrl?: (url: string) => void;
  internalLinks?: SkillInternalLinks;
  fileLinks?: MarkdownFileLinks;
}

/**
 * Read-only Markdown view.
 *
 * Security boundaries: frontmatter is hidden, raw HTML is skipped, Markdown is
 * sanitized, and remote images are never loaded. External links are https-only
 * and go through the opener. Relative links and images stay inside the skill:
 * they select a file in the content browser, whose backend guards every path.
 */
export const SkillMarkdown = memo(function SkillMarkdown({
  content,
  onOpenUrl,
  internalLinks,
  fileLinks,
}: SkillMarkdownProps) {
  const { t } = useTranslation("detail");
  const open = onOpenUrl ?? openExternal;
  // A stable component map keeps ReactMarkdown from remounting every node when
  // an unrelated parent re-render happens (e.g. typing in the search box).
  const components = useMemo<Components>(
    () => ({
      h1: MarkdownHeading2,
      h2: MarkdownHeading2,
      h3: MarkdownHeading3,
      h4: MarkdownHeading4,
      pre: ({ children }) => <pre tabIndex={0}>{children}</pre>,
      a: ({ href, children }) => (
        <SafeLink href={href} onOpen={open} internalLinks={internalLinks ?? fileLinks}>
          {children}
        </SafeLink>
      ),
      img: ({ src, alt }) => {
        const url = typeof src === "string" ? src : "";
        const label = alt?.trim() || t("content.image.unnamed");
        if (isHttpsUrl(url)) {
          return (
            <span className="my-1 inline-flex flex-wrap items-center gap-1 rounded-sm border border-border bg-raised px-1.5 py-0.5 text-[12px] text-muted-foreground">
              <span>{t("content.image.label", { label })}</span>
              <SafeLink href={url} onOpen={open}>
                {t("content.image.openImage")}
              </SafeLink>
            </span>
          );
        }
        if (internalLinks && url && safeMarkdownUrl(url) === url) {
          return (
            <InternalImage
              src={url}
              alt={label}
              internalLinks={internalLinks}
            />
          );
        }
        const filePath = fileLinks ? resolveSkillRelativePath(fileLinks.baseDir, url) : null;
        if (fileLinks && filePath) {
          return (
            <ImageNote
              label={label}
              note={t("content.image.bundled")}
              onOpen={() => fileLinks.onNavigate(filePath)}
            />
          );
        }
        return (
          <ImageNote
            label={label}
            note={
              /^https?:\/\//i.test(url)
                ? t("content.image.remoteMissing")
                : t("content.image.localMissing")
            }
          />
        );
      },
    }),
    [open, internalLinks, fileLinks, t],
  );

  return (
    <div className="skill-markdown" data-testid="skill-markdown-rendered">
      <ReactMarkdown
        skipHtml
        urlTransform={safeMarkdownUrl}
        rehypePlugins={[[rehypeSanitize, sanitizeSchema]]}
        components={components}
      >
        {stripFrontmatter(content)}
      </ReactMarkdown>
    </div>
  );
});
