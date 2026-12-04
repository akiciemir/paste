# Contributing

1. Fork the repository and create a branch from `main`.
2. Make the change. Keep it small and focused.
3. Run the checks before committing:

   ```powershell
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

4. Add a test for new behavior when it can be tested without a real desktop session.
5. Keep `README.md` (English) and `README.tr.md` (Turkish) in step.
6. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages, for example `fix: keep sensitive items out of history.json`.
7. Open a pull request that says what changed and why.

By contributing, you agree that your contribution is licensed under GPL-3.0.

---

# Katkı

1. Depoyu fork edin ve `main` dalından yeni bir dal açın.
2. Değişikliği yapın. Küçük ve tek konulu tutun.
3. Commit etmeden önce kontrolleri çalıştırın:

   ```powershell
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

4. Gerçek masaüstü oturumu olmadan test edilebilen her yeni davranış için test ekleyin.
5. `README.md` (İngilizce) ve `README.tr.md` (Türkçe) senkron kalsın.
6. Commit mesajlarında [Conventional Commits](https://www.conventionalcommits.org/) kullanın, örneğin `fix: keep sensitive items out of history.json`.
7. Neyin neden değiştiğini anlatan bir pull request açın.

Katkı yaparak katkınızın GPL-3.0 ile lisanslanmasını kabul etmiş olursunuz.
