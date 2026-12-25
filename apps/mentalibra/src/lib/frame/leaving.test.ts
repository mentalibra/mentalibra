import { describe, expect, it, vi } from "vitest";
import { mayGoBack, mayLeave, type Leaving } from "./leaving";

const withForm = (changed: boolean) => {
  const form = { hasChanges: () => changed, close: vi.fn() };
  const leaving: Leaving = { form, asked: false };
  return { form, leaving };
};

describe("mayLeave", () => {
  it("lets go without a form or without changes", () => {
    expect(mayLeave({ form: null, asked: false })).toBe(true);
    const { leaving } = withForm(false);
    expect(mayLeave(leaving)).toBe(true);
    expect(leaving.form).toBeNull();
  });

  it("asks exactly once about typed input", () => {
    const { leaving } = withForm(true);
    expect(mayLeave(leaving)).toBe(false);
    expect(leaving.asked).toBe(true);
    expect(mayLeave(leaving)).toBe(true);
    expect(leaving).toEqual({ form: null, asked: false });
  });
});

describe("mayGoBack", () => {
  it("changes the page if no form is open", () => {
    expect(mayGoBack({ form: null, asked: false })).toBe(true);
  });

  it("closes an unchanged form first", () => {
    const { form, leaving } = withForm(false);
    expect(mayGoBack(leaving)).toBe(false);
    expect(form.close).toHaveBeenCalledOnce();
    expect(mayGoBack(leaving)).toBe(true);
  });

  it("asks once before it closes a changed form", () => {
    const { form, leaving } = withForm(true);
    expect(mayGoBack(leaving)).toBe(false);
    expect(form.close).not.toHaveBeenCalled();
    expect(mayGoBack(leaving)).toBe(false);
    expect(form.close).toHaveBeenCalledOnce();
    expect(mayGoBack(leaving)).toBe(true);
  });
});
