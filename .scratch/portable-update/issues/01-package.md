# 统一版本和签名发布
Status: ready-for-human

生成四文件 ZIP、签名和 latest.json。校验标签，区分正式版与 RC，验证缺密钥时停止发布。

## Comments

已实现标签校验、版本同步、打包、P-256 签名和发布工作流。通过错误标签、空密钥拒绝检查。GitHub 线上验证见 04。
