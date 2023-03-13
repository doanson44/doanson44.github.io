---
name: smart-build
description: "Automatically trigger a full build cycle: trunk build --release, and auto-fix any compilation errors. Use when: the user types 'build', 'smart build', or requests an automatic build cycle with error fixing (without pulling)."
---

# Smart Build Skill

When the user triggers this skill (e.g., by typing `build`), you MUST follow these steps exactly:

1. **Quality Check**:
   - Run `cargo fmt --check` to catch any formatting issues.
   - Run `cargo check --target wasm32-unknown-unknown` to ensure compilation.
   - Run `cargo test` to ensure unit tests pass.
   - Run `cargo clippy --target wasm32-unknown-unknown -- -D warnings` to catch linting errors before building.

2. **Run Build**:
   - Run the production build command: `trunk build --release`.

3. **Check for Errors and Auto-Fix**:
   - Wait for the commands to complete.
   - If both the quality checks and `trunk build` succeed, notify the user.
   - If any fail with compilation, linting, or formatting errors (e.g., Rust compiler errors, missing dependencies, clippy warnings, formatting issues):
     - Analyze the error output carefully.
     - For formatting errors, run `cargo fmt` to automatically fix them.
     - For other errors, use your editing tools to fix the code automatically.
     - After applying fixes, loop back to Step 1 to re-run the checks and build.
     - Continue this process until all commands succeed.

4. **Completion**:
   - Once the build completes successfully, report back to the user that the check, build, and any necessary fixes were completed successfully.
