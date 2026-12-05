"use client";

import { memo, type ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";

interface HeroEntranceProps {
  children: ReactNode;
  step?: number;
  className?: string;
}

/**
 * Staggered initial reveal for above-the-fold hero elements.
 * Motivates reading order from headline -> value proposition -> primary action.
 */
export const HeroEntrance = memo(function HeroEntrance({
  children,
  step = 0,
  className,
}: HeroEntranceProps) {
  const reduce = useReducedMotion();

  if (reduce) {
    return <div className={className}>{children}</div>;
  }

  return (
    <motion.div
      className={className}
      initial={{ opacity: 0, y: 16 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{
        type: "spring",
        stiffness: 240,
        damping: 26,
        delay: step * 0.06,
      }}
    >
      {children}
    </motion.div>
  );
});

interface SectionRevealProps {
  children: ReactNode;
  delay?: number;
  className?: string;
}

/**
 * Scroll-triggered entrance for major architectural blocks using whileInView.
 * Degrades cleanly to static markup under prefers-reduced-motion.
 */
export const SectionReveal = memo(function SectionReveal({
  children,
  delay = 0,
  className,
}: SectionRevealProps) {
  const reduce = useReducedMotion();

  if (reduce) {
    return <div className={className}>{children}</div>;
  }

  return (
    <motion.div
      className={className}
      initial={{ opacity: 0, y: 20 }}
      whileInView={{ opacity: 1, y: 0 }}
      viewport={{ once: true, amount: 0.18 }}
      transition={{
        type: "spring",
        stiffness: 210,
        damping: 26,
        delay,
      }}
    >
      {children}
    </motion.div>
  );
});

interface ActiveTabPillProps {
  layoutId: string;
}

/**
 * Shared-element spring indicator acknowledging tab switches on compact viewports.
 */
export const ActiveTabPill = memo(function ActiveTabPill({ layoutId }: ActiveTabPillProps) {
  const reduce = useReducedMotion();

  if (reduce) {
    return (
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 rounded-md border border-[var(--accent)] bg-[var(--bg-hover)]"
      />
    );
  }

  return (
    <motion.span
      aria-hidden="true"
      layoutId={layoutId}
      className="pointer-events-none absolute inset-0 rounded-md border border-[var(--accent)] bg-[var(--bg-hover)]"
      transition={{
        type: "spring",
        stiffness: 380,
        damping: 32,
      }}
    />
  );
});
