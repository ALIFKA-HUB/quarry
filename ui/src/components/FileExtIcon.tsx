import { memo } from "react";
import { FileCode } from "@phosphor-icons/react/dist/csr/FileCode";
import { FileDoc } from "@phosphor-icons/react/dist/csr/FileDoc";
import { FileMd } from "@phosphor-icons/react/dist/csr/FileMd";
import { FilePdf } from "@phosphor-icons/react/dist/csr/FilePdf";
import { FileRs } from "@phosphor-icons/react/dist/csr/FileRs";
import { FileText } from "@phosphor-icons/react/dist/csr/FileText";

interface FileExtIconProps {
  ext: string;
}

const CODE_EXTENSIONS = new Set([
  "py",
  "js",
  "ts",
  "tsx",
  "jsx",
  "html",
  "css",
  "json",
  "toml",
  "yaml",
  "yml",
  "c",
  "cpp",
  "h",
  "java",
  "go",
]);

export const FileExtIcon = memo(function FileExtIcon({ ext }: FileExtIconProps) {
  const clean = ext.toLowerCase();
  const sharedProps = {
    size: 16,
    weight: "regular" as const,
    "aria-hidden": true as const,
    className: "shrink-0 text-[var(--fg-secondary)]",
  };

  if (clean === "pdf") {
    return <FilePdf {...sharedProps} />;
  }
  if (clean === "docx" || clean === "doc") {
    return <FileDoc {...sharedProps} />;
  }
  if (clean === "rs") {
    return <FileRs {...sharedProps} />;
  }
  if (clean === "md" || clean === "markdown") {
    return <FileMd {...sharedProps} />;
  }
  if (CODE_EXTENSIONS.has(clean)) {
    return <FileCode {...sharedProps} />;
  }
  return <FileText {...sharedProps} />;
});
