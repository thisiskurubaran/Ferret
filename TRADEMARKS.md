# Trademarks

"Ferret", as the name of this app, and the Ferret logo are trademarks of Kurubaran Anandhan. They are not registered. The logo is in `design/` and in `src-tauri/icons/`.

The GPL covers the code. It gives no right to use the name or logo as your own, and section 7(e) of the license allows that limit. The rules below exist so that people can tell the original app from changed versions.

## You may, without asking

- Say that your project is based on Ferret, works with Ferret or is a plugin for Ferret.
- Use the name and logo in articles, reviews, videos and talks about Ferret.
- Share unchanged copies of the official releases under the Ferret name.
- Keep the name and logo in a fork on GitHub that you use to prepare a contribution.

## Please do not

- Release a changed version under the name Ferret, or under a name or logo that is easily confused with it.
- Suggest that Kurubaran Anandhan or this project made, checked or supports your version.
- Use the name or logo for another product, a company, a domain or a social media account that looks official.
- Register the name or logo, or something close to it, as a trademark.

## If you release a fork

1. Choose another name.
2. Replace the logo in `design/`, `src-tauri/icons/` and `ui/src/shared/Logo.tsx`.
3. Change `productName` and `identifier` in `src-tauri/tauri.conf.json`, and `BUNDLE_ID` in `src-tauri/src/main.rs`. The identifier `app.ferret.io` belongs to this app, and two apps that share it would also share data and permissions.
4. Keep the copyright notices, and say that your app is based on Ferret.

"Based on Ferret by Kurubaran Anandhan" is fine.

## Names of others

Apple, Mac, macOS, Finder, Spotlight, Quick Look, iCloud and Xcode are trademarks of Apple Inc. Ollama, ClamAV and other names belong to their owners. Ferret mentions them only to say what it works with. None of these companies or projects made or endorsed Ferret.

## Permission

For any other use, open an [issue](https://github.com/thisiskurubaran/Ferret/issues) and describe what you plan.
