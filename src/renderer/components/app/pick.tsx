import { Check, ChevronDown } from "lucide-react";
import {
  Children,
  Fragment,
  isValidElement,
  type ReactElement,
  type ReactNode,
} from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/renderer/components/ui/dropdown-menu";
import { cn } from "@/renderer/lib/utils";

type OptionProps = {
  value?: string | number;
  disabled?: boolean;
  children?: ReactNode;
};

type PickOption = { value: string; label: ReactNode; disabled: boolean };

function collect(children: ReactNode, into: PickOption[]): PickOption[] {
  Children.forEach(children, (child) => {
    if (!isValidElement(child)) return;
    if (child.type === Fragment) {
      collect(
        (child as ReactElement<{ children?: ReactNode }>).props.children,
        into,
      );
      return;
    }
    if (child.type !== "option") return;
    const {
      value,
      disabled,
      children: label,
    } = (child as ReactElement<OptionProps>).props;
    into.push({
      value: String(value ?? ""),
      label,
      disabled: Boolean(disabled),
    });
  });
  return into;
}

/**
 * Pengganti `<select>` dengan daftar pilihan yang mengikuti tema Vestra
 * (popup `<select>` bawaan digambar sistem operasi dan tidak bisa ditata).
 * Menerima `<option>` sebagai anak dan memanggil `onChange` dengan bentuk
 * event yang sama, jadi pemakaiannya tidak berubah.
 */
export function Pick({
  value,
  onChange,
  children,
  className,
  title,
  "aria-label": ariaLabel,
}: {
  value: string | number;
  onChange: (event: { target: { value: string } }) => void;
  children: ReactNode;
  className?: string;
  title?: string;
  "aria-label"?: string;
}) {
  const options = collect(children, []);
  const current = options.find((option) => option.value === String(value));
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          className={cn("vsel", className)}
          title={title}
          aria-label={ariaLabel}
        >
          <span className="trunc">{current?.label ?? ""}</span>
          <ChevronDown aria-hidden />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="vsel-menu">
        {options
          .filter((option) => !(option.disabled && option.value === ""))
          .map((option) => (
            <DropdownMenuItem
              key={option.value}
              disabled={option.disabled}
              data-on={option.value === String(value) || undefined}
              onSelect={() => {
                if (option.value !== String(value))
                  onChange({ target: { value: option.value } });
              }}
            >
              <span className="trunc">{option.label}</span>
              {option.value === String(value) ? <Check aria-hidden /> : null}
            </DropdownMenuItem>
          ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
