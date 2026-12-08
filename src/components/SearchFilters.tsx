// Sort order and category pickers for Modrinth / CurseForge searches.
import { useEffect, useState } from "react";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { listCategories, sortLabels, type Category, type ContentKind, type SortKey } from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { ModSource } from "@/types";

const ALL = "all";

interface SearchFiltersProps {
  source: ModSource;
  kind: ContentKind | "modpack";
  sort: SortKey;
  onSortChange: (sort: SortKey) => void;
  /** "" for all categories */
  category: string;
  onCategoryChange: (category: string) => void;
  className?: string;
}

export function SearchFilters({ source, kind, sort, onSortChange, category, onCategoryChange, className }: SearchFiltersProps) {
  const [categories, setCategories] = useState<Category[]>([]);

  useEffect(() => {
    let stale = false;
    setCategories([]);
    listCategories(source, kind)
      .then((list) => !stale && setCategories(list))
      .catch(() => {}); // the filter just stays at "All categories"
    return () => {
      stale = true;
    };
  }, [source, kind]);

  const sortItems = (Object.keys(sortLabels) as SortKey[]).map((k) => ({ value: k, label: sortLabels[k] }));
  const categoryItems = [
    { value: ALL, label: "All categories" },
    ...categories.map((c) => ({ value: c.id, label: c.group ? `${c.group}: ${c.name}` : c.name })),
  ];
  const groups = [...new Set(categories.map((c) => c.group))];

  return (
    <div className={cn("flex items-center gap-2", className)}>
      <Select items={sortItems} value={sort} onValueChange={(v) => v && onSortChange(v as SortKey)}>
        <SelectTrigger className="w-40" aria-label="Sort by">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {sortItems.map((i) => (
            <SelectItem key={i.value} value={i.value}>
              {i.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Select items={categoryItems} value={category || ALL} onValueChange={(v) => onCategoryChange(!v || v === ALL ? "" : v)}>
        <SelectTrigger className="w-48" aria-label="Category">
          <SelectValue />
        </SelectTrigger>
        <SelectContent className="max-h-80">
          <SelectItem value={ALL}>All categories</SelectItem>
          {groups.map((g) => (
            <SelectGroup key={g || "main"}>
              {g && (
                <>
                  <SelectSeparator />
                  <SelectLabel>{g}</SelectLabel>
                </>
              )}
              {categories
                .filter((c) => c.group === g)
                .map((c) => (
                  <SelectItem key={c.id} value={c.id}>
                    {c.name}
                  </SelectItem>
                ))}
            </SelectGroup>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}
