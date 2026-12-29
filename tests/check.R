out <- Sys.getenv('RDS_OUTPUT', 'build')
a <- readRDS('tests/lm.rds')
b <- readRDS(file.path(out,'lm.rds'))
z <- data.frame(wt=c(1.7,3.2))
stopifnot(identical(class(a),class(b)), identical(coef(a),coef(b)),
          identical(summary(a)$coefficients,summary(b)$coefficients),
          identical(predict(a,z),predict(b,z)), identical(residuals(a),residuals(b)),
          identical(readRDS('tests/frame.rds'),readRDS(file.path(out,'frame.rds'))))